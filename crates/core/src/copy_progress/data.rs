//! The data of one file: its data ranges (holes stay holes) through `copy_file_range`, in chunks so cancel, pause
//! and progress answer within a moment.

use std::{
    fs::File,
    io::{Seek, SeekFrom},
    path::Path,
};

use super::{
    Conflict, Progress, ProgressEmitter,
    run_state::RunState,
    sparse::{self, Segment},
};

/// Bytes per copy call: small enough for cancel and progress to answer within a moment on a slow disk.
pub(super) const COPY_CHUNK: u64 = 4 << 20;

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Copies the data ranges of `input`; `false` when cancelled.
    pub(super) fn copy_data<F: FnMut(Progress)>(
        &mut self,
        mut input: &File,
        output: &mut File,
        src: &Path,
        emitter: &mut ProgressEmitter<F>,
    ) -> std::io::Result<bool> {
        let segments = sparse::data_segments(input);
        let sparse = segments != [Segment { start: 0, end: None }];
        let mut copier = Copier::default();
        let mut pos = 0;
        for segment in segments {
            // a hole costs nothing to copy but counts toward the progress like the data does
            self.bytes_done += segment.start.saturating_sub(pos);
            pos = segment.start;
            if sparse {
                input.seek(SeekFrom::Start(pos))?;
                output.seek(SeekFrom::Start(pos))?;
            }
            loop {
                self.wait_if_paused();
                if self.cancel.is_cancelled() {
                    return Ok(false);
                }
                let want = segment.end.map_or(COPY_CHUNK, |end| COPY_CHUNK.min(end - pos));
                if want == 0 {
                    break;
                }
                let n = copier.copy(input, output, want)?;
                if n == 0 {
                    break;
                }
                pos += n;
                self.bytes_done += n;
                self.bytes_total = self.bytes_total.max(self.bytes_done);
                self.emit(emitter, src, false);
            }
        }
        if sparse {
            let len = input.metadata()?.len();
            output.set_len(len)?;
            self.bytes_done += len.saturating_sub(pos);
        }
        Ok(true)
    }
}

/// `std::io::copy` between two files asks both for their metadata on every call and probes `sendfile` after the
/// end, four extra system calls per call that dominate copying many small files; this calls `copy_file_range`
/// directly (in-kernel, reflinks on btrfs and XFS) and falls back to `std::io::copy` where it is refused.
#[derive(Default)]
struct Copier {
    fallback: bool,
    copied_any: bool,
}

impl Copier {
    fn copy(&mut self, input: &File, output: &mut File, want: u64) -> std::io::Result<u64> {
        if !self.fallback {
            match copy_file_range(input, output, want) {
                // pseudo files (procfs, sysfs) answer 0 though they have data: only a later 0 is the end
                Ok(0) if !self.copied_any => self.fallback = true,
                Ok(n) => {
                    self.copied_any = true;
                    return Ok(n);
                }
                Err(e) if refused(&e) => self.fallback = true,
                Err(e) => return Err(e),
            }
        }
        std::io::copy(&mut std::io::Read::take(input, want), output)
    }
}

/// Cross file system copies on older kernels, file systems without support and sandboxes that filter the call.
fn refused(e: &std::io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(libc::EXDEV | libc::ENOSYS | libc::EOPNOTSUPP | libc::EINVAL | libc::EPERM | libc::EBADF)
    )
}

fn copy_file_range(input: &File, output: &File, want: u64) -> std::io::Result<u64> {
    use std::os::fd::AsRawFd;
    let len = usize::try_from(want).unwrap_or(usize::MAX);
    loop {
        // SAFETY: two descriptors of live files; null offsets make the kernel use and advance the file offsets.
        let n = unsafe {
            libc::copy_file_range(
                input.as_raw_fd(),
                std::ptr::null_mut(),
                output.as_raw_fd(),
                std::ptr::null_mut(),
                len,
                0,
            )
        };
        if let Ok(n) = u64::try_from(n) {
            return Ok(n);
        }
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}
