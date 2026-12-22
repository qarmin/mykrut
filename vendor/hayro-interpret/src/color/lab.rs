use super::ToRgb;
use super::icc::ICCProfile;
use hayro_syntax::object::Dict;
use hayro_syntax::object::dict::keys::RANGE;

#[derive(Debug, Clone)]
pub(crate) struct Lab {
    pub(super) range: [f32; 4],
    profile: ICCProfile,
}

impl Lab {
    pub(super) fn new(dict: &Dict<'_>) -> Option<Self> {
        let range = dict.get::<[f32; 4]>(RANGE).unwrap_or([-100.0, 100.0, -100.0, 100.0]);
        let profile = ICCProfile::lab();

        Some(Self { range, profile })
    }
}

impl ToRgb for Lab {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.profile.convert(input, output)
    }

    fn convert_in_place(&self, input: &mut [u8]) -> Option<()> {
        self.profile.convert_in_place(input)
    }
}
