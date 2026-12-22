use super::{ToLuma, ToRgb};
use imagia::SrgbTransform;
use std::fmt::{Debug, Formatter};
use std::sync::{Arc, LazyLock};

const SRGB_MARKER: &[u8] = b"sRGB";
const LAB_SIGNATURE: &[u8] = b"Lab ";

struct ICCColorRepr {
    number_components: usize,
    is_srgb: bool,
    is_lab: bool,
    transform: SrgbTransform,
}

#[derive(Clone)]
pub(crate) struct ICCProfile(Arc<ICCColorRepr>);

impl Debug for ICCProfile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "ICCColor {{..}}")
    }
}

impl ICCProfile {
    pub(super) fn new(profile: &[u8], number_components: usize) -> Option<Self> {
        let is_srgb = profile.get(52..56) == Some(SRGB_MARKER);
        let is_lab = profile.get(16..20) == Some(LAB_SIGNATURE);
        if is_lab {
            return (number_components == 3).then(Self::lab);
        }
        let transform = SrgbTransform::new(profile).ok()?;
        Self::from_transform(transform, is_srgb, number_components)
    }

    /// The PDF `Lab` colour space; the white point is not applied (moxcms ignored it for the Lab profile as well).
    pub(super) fn lab() -> Self {
        static LAB: LazyLock<ICCProfile> = LazyLock::new(|| {
            ICCProfile(Arc::new(ICCColorRepr {
                number_components: 3,
                is_srgb: false,
                is_lab: true,
                transform: SrgbTransform::lab(),
            }))
        });
        LAB.clone()
    }

    fn from_transform(transform: SrgbTransform, is_srgb: bool, number_components: usize) -> Option<Self> {
        if transform.channels() != number_components {
            return None;
        }
        Some(Self(Arc::new(ICCColorRepr {
            number_components,
            is_srgb,
            is_lab: false,
            transform,
        })))
    }

    pub(super) fn number_components(&self) -> usize {
        self.0.number_components
    }

    pub(super) fn is_srgb(&self) -> bool {
        self.0.is_srgb
    }

    pub(super) fn is_lab(&self) -> bool {
        self.0.is_lab
    }
}

impl ToRgb for ICCProfile {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.0.transform.to_rgb(input, output);
        Some(())
    }

    fn convert_in_place(&self, input: &mut [u8]) -> Option<()> {
        if self.is_srgb() {
            return Some(());
        }
        if self.number_components() != 3 {
            return None;
        }
        let source = input.to_vec();
        self.0.transform.to_rgb(&source, input);
        Some(())
    }
}

impl ToLuma for ICCProfile {
    fn to_luma(&self, input: &mut [u8]) -> Option<()> {
        if self.number_components() != 1 {
            return None;
        }
        self.0.transform.gray_in_place(input).then_some(())
    }
}
