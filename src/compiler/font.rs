//! Original compact Arabic bitmap font for the Burhan VGA Mode 13h renderer.
//!
//! Each glyph is 8 pixels wide by 16 pixels high. The source shapes are hand-authored
//! 8x8 masks expanded vertically; joining variants add left/right connector strokes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoiningKind {
    NonJoining,
    RightJoining,
    DualJoining,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Isolated,
    Final,
    Initial,
    Medial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphForms {
    pub isolated: [u8; 16],
    pub final_form: [u8; 16],
    pub initial: [u8; 16],
    pub medial: [u8; 16],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapedGlyph {
    pub character: char,
    pub form: Form,
    pub bitmap: [u8; 16],
}

#[derive(Debug, Clone, Copy)]
struct BaseGlyph {
    character: char,
    rows: [u8; 8],
    joining: JoiningKind,
}

/// The 28 Arabic alphabet letters plus hamza as an independent glyph.
pub const ARABIC_LETTERS: [char; 29] = [
    'ء', 'ا', 'ب', 'ت', 'ث', 'ج', 'ح', 'خ', 'د', 'ذ',
    'ر', 'ز', 'س', 'ش', 'ص', 'ض', 'ط', 'ظ', 'ع', 'غ',
    'ف', 'ق', 'ك', 'ل', 'م', 'ن', 'ه', 'و', 'ي',
];

const BASE_GLYPHS: [BaseGlyph; 29] = [
    BaseGlyph { character: 'ء', rows: [0x00, 0x00, 0x18, 0x24, 0x3C, 0x08, 0x10, 0x00], joining: JoiningKind::NonJoining },
    BaseGlyph { character: 'ا', rows: [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'ب', rows: [0x00, 0x00, 0x18, 0x24, 0x42, 0x42, 0x7E, 0x08], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ت', rows: [0x24, 0x00, 0x18, 0x24, 0x42, 0x42, 0x7E, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ث', rows: [0x24, 0x42, 0x00, 0x18, 0x24, 0x42, 0x7E, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ج', rows: [0x00, 0x00, 0x3C, 0x42, 0x40, 0x5E, 0x20, 0x18], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ح', rows: [0x00, 0x00, 0x3C, 0x42, 0x40, 0x5E, 0x20, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'خ', rows: [0x18, 0x00, 0x3C, 0x42, 0x40, 0x5E, 0x20, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'د', rows: [0x00, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x30, 0x00], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'ذ', rows: [0x18, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x30, 0x00], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'ر', rows: [0x00, 0x00, 0x00, 0x20, 0x40, 0x40, 0x30, 0x18], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'ز', rows: [0x18, 0x00, 0x00, 0x20, 0x40, 0x40, 0x30, 0x18], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'س', rows: [0x00, 0x00, 0x00, 0x54, 0xAA, 0xAA, 0x7E, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ش', rows: [0x24, 0x42, 0x16, 0x2A, 0x52, 0x42, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ص', rows: [0x00, 0x00, 0x3C, 0x42, 0x5E, 0x42, 0x7C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ض', rows: [0x18, 0x00, 0x3C, 0x42, 0x5E, 0x42, 0x7C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ط', rows: [0x18, 0x18, 0x7E, 0x42, 0x42, 0x42, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ظ', rows: [0x24, 0x00, 0x7E, 0x42, 0x42, 0x42, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ع', rows: [0x00, 0x00, 0x18, 0x24, 0x44, 0x3A, 0x04, 0x38], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'غ', rows: [0x18, 0x00, 0x18, 0x24, 0x44, 0x3A, 0x04, 0x38], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ف', rows: [0x18, 0x00, 0x3C, 0x42, 0x42, 0x7E, 0x42, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ق', rows: [0x24, 0x00, 0x3C, 0x42, 0x42, 0x7E, 0x42, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ك', rows: [0x00, 0x42, 0x44, 0x48, 0x70, 0x48, 0x44, 0x3E], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ل', rows: [0x08, 0x18, 0x28, 0x48, 0x48, 0x48, 0x3E, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'م', rows: [0x00, 0x00, 0x3C, 0x42, 0x5A, 0x66, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ن', rows: [0x18, 0x00, 0x18, 0x24, 0x42, 0x42, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'ه', rows: [0x00, 0x00, 0x3C, 0x42, 0x5A, 0x42, 0x3C, 0x00], joining: JoiningKind::DualJoining },
    BaseGlyph { character: 'و', rows: [0x00, 0x00, 0x18, 0x24, 0x24, 0x18, 0x20, 0x10], joining: JoiningKind::RightJoining },
    BaseGlyph { character: 'ي', rows: [0x00, 0x00, 0x18, 0x24, 0x42, 0x42, 0x3C, 0x24], joining: JoiningKind::DualJoining },
];

const FALLBACK_ROWS: [u8; 8] = [0x7E, 0x42, 0x5A, 0x5A, 0x5A, 0x42, 0x7E, 0x00];

fn normalize_arabic(character: char) -> char {
    match character {
        'أ' | 'إ' | 'آ' => 'ا',
        'ؤ' => 'و',
        'ئ' | 'ى' => 'ي',
        _ => character,
    }
}

fn is_diacritic(character: char) -> bool {
    matches!(character as u32, 0x064B..=0x065F | 0x0670)
}

fn base_glyph(character: char) -> Option<BaseGlyph> {
    let normalized = match character {
        'ة' => 'ه',
        _ => normalize_arabic(character),
    };
    BASE_GLYPHS.iter().copied().find(|glyph| glyph.character == normalized)
}

fn build_bitmap(rows: [u8; 8], connect_previous: bool, connect_next: bool) -> [u8; 16] {
    let mut bitmap = [0u8; 16];
    for (index, source_row) in rows.into_iter().enumerate() {
        let mut row = source_row;
        if index == 5 || index == 6 {
            if connect_previous {
                row |= 0x01;
            }
            if connect_next {
                row |= 0x80;
            }
        }
        bitmap[index * 2] = row;
        bitmap[index * 2 + 1] = row;
    }
    bitmap
}

fn target_glyph_bitmap(character: char) -> Option<([u8; 16], JoiningKind)> {
    let glyph = match character {
        'س' => (
            [
                0x00, 0x00, 0x00, 0x00, 0x66, 0x93, 0x93, 0x93, 0x93, 0x7E, 0x3C, 0x00, 0x00,
                0x00, 0x00, 0x00,
            ],
            JoiningKind::DualJoining,
        ),
        'ي' => (
            [
                0x00, 0x00, 0x00, 0x00, 0x18, 0x24, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x18, 0x24,
                0x24, 0x00, 0x00,
            ],
            JoiningKind::DualJoining,
        ),
        'ا' => (
            [
                0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18,
                0x00, 0x00, 0x00,
            ],
            JoiningKind::RightJoining,
        ),
        'د' => (
            [
                0x00, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x40, 0x30, 0x1C, 0x06, 0x00,
                0x00, 0x00, 0x00,
            ],
            JoiningKind::RightJoining,
        ),
        'ة' => (
            [
                0x24, 0x24, 0x00, 0x00, 0x00, 0x3C, 0x42, 0x81, 0x81, 0x81, 0x81, 0x42, 0x3C,
                0x00, 0x00, 0x00,
            ],
            JoiningKind::RightJoining,
        ),
        _ => return None,
    };
    Some(glyph)
}

fn add_joining_edges(
    mut bitmap: [u8; 16],
    connect_previous: bool,
    connect_next: bool,
) -> [u8; 16] {
    for row in 9..=11 {
        if connect_previous {
            bitmap[row] |= 0x01;
        }
        if connect_next {
            bitmap[row] |= 0x80;
        }
    }
    bitmap
}

fn target_glyph_forms(bitmap: [u8; 16], joining: JoiningKind) -> GlyphForms {
    let connects_next = joining == JoiningKind::DualJoining;
    GlyphForms {
        isolated: bitmap,
        final_form: add_joining_edges(bitmap, true, false),
        initial: add_joining_edges(bitmap, false, connects_next),
        medial: add_joining_edges(bitmap, true, connects_next),
    }
}

fn fallback_forms() -> GlyphForms {
    let isolated = build_bitmap(FALLBACK_ROWS, false, false);
    GlyphForms {
        isolated,
        final_form: build_bitmap(FALLBACK_ROWS, true, false),
        initial: build_bitmap(FALLBACK_ROWS, false, true),
        medial: build_bitmap(FALLBACK_ROWS, true, true),
    }
}

pub fn glyph_forms(character: char) -> GlyphForms {
    if character == '>' {
        let chevron = [
            0x00, 0x00, 0x80, 0x40, 0x20, 0x10, 0x20, 0x40,
            0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        return GlyphForms {
            isolated: chevron,
            final_form: chevron,
            initial: chevron,
            medial: chevron,
        };
    }

    if let Some((bitmap, joining)) = target_glyph_bitmap(normalize_arabic(character)) {
        return target_glyph_forms(bitmap, joining);
    }

    let Some(glyph) = base_glyph(character) else {
        if character == ' ' {
            return GlyphForms {
                isolated: [0; 16],
                final_form: [0; 16],
                initial: [0; 16],
                medial: [0; 16],
            };
        }
        return fallback_forms();
    };

    GlyphForms {
        isolated: build_bitmap(glyph.rows, false, false),
        final_form: build_bitmap(glyph.rows, true, false),
        initial: build_bitmap(glyph.rows, false, glyph.joining == JoiningKind::DualJoining),
        medial: build_bitmap(
            glyph.rows,
            true,
            glyph.joining == JoiningKind::DualJoining,
        ),
    }
}

pub fn bitmap_for(character: char, form: Form) -> [u8; 16] {
    let forms = glyph_forms(character);
    match form {
        Form::Isolated => forms.isolated,
        Form::Final => forms.final_form,
        Form::Initial => forms.initial,
        Form::Medial => forms.medial,
    }
}

fn can_connect_to_previous(character: char) -> bool {
    base_glyph(character)
        .is_some_and(|glyph| glyph.joining != JoiningKind::NonJoining)
}

fn can_connect_to_next(character: char) -> bool {
    // These Arabic variants only connect to the preceding letter.
    if matches!(character, 'أ' | 'إ' | 'آ' | 'ؤ' | 'ة' | 'ى') {
        return false;
    }
    base_glyph(character)
        .is_some_and(|glyph| glyph.joining == JoiningKind::DualJoining)
}

/// Bit 0: can join to a preceding letter; bit 1: can join to a following letter.
pub fn joining_flags(character: char) -> u8 {
    let can_previous = can_connect_to_previous(character);
    let can_next = can_connect_to_next(character);
    u8::from(can_previous) | (u8::from(can_next) << 1)
}

pub fn shape_text(text: &str) -> Vec<ShapedGlyph> {
    let characters: Vec<char> = text.chars()
        .filter(|ch| !is_diacritic(*ch) && !matches!(*ch, '\n' | '\r'))
        .collect();
    let mut shaped = Vec::with_capacity(characters.len());

    for (index, character) in characters.iter().copied().enumerate() {
        if character == ' ' {
            shaped.push(ShapedGlyph {
                character,
                form: Form::Isolated,
                bitmap: [0; 16],
            });
            continue;
        }

        let normalized = normalize_arabic(character);
        let joins_previous = index > 0
            && can_connect_to_next(characters[index - 1])
            && can_connect_to_previous(character);
        let joins_next = index + 1 < characters.len()
            && can_connect_to_next(character)
            && can_connect_to_previous(characters[index + 1]);

        let form = match (joins_previous, joins_next) {
            (true, true) => Form::Medial,
            (true, false) => Form::Final,
            (false, true) => Form::Initial,
            (false, false) => Form::Isolated,
        };

        shaped.push(ShapedGlyph {
            character: normalized,
            form,
            bitmap: bitmap_for(normalized, form),
        });
    }

    shaped
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{glyph_forms, shape_text, Form, ARABIC_LETTERS};

    #[test]
    fn provides_a_16_row_bitmap_for_every_arabic_letter() {
        assert_eq!(ARABIC_LETTERS.len(), 29);
        for character in ARABIC_LETTERS {
            let forms = glyph_forms(character);
            assert_eq!(forms.isolated.len(), 16);
            assert!(forms.isolated.iter().any(|row| *row != 0));
        }
    }

    #[test]
    fn provides_contextual_forms_for_dual_joining_letters() {
        let forms = glyph_forms('ب');
        assert_ne!(forms.isolated, forms.final_form);
        assert_ne!(forms.isolated, forms.initial);
        assert_ne!(forms.medial, forms.isolated);
    }

    #[test]
    fn renders_the_shell_prompt_greater_than_sign_as_a_real_glyph() {
        let chevron = super::bitmap_for('>', Form::Isolated);
        assert!(chevron.iter().any(|row| *row != 0));
        assert_ne!(chevron, super::bitmap_for('?', Form::Isolated));
    }

    #[test]
    fn exposes_directional_joining_flags_for_live_rendering() {
        use super::joining_flags;
        assert_eq!(joining_flags('م'), 0b11);
        assert_eq!(joining_flags('ر'), 0b01);
        assert_eq!(joining_flags('ا'), 0b01);
        assert_eq!(joining_flags(' '), 0);
    }

    #[test]
    fn ignores_line_breaks_when_building_static_glyph_runs() {
        let glyphs = shape_text("أ\nب\r\nج");
        assert_eq!(glyphs.len(), 3);
        assert_eq!(
            glyphs.iter().map(|glyph| glyph.character).collect::<Vec<_>>(),
            vec!['ا', 'ب', 'ج']
        );
    }

    #[test]
    fn shapes_a_word_into_initial_medial_and_final_forms() {
        let glyphs = shape_text("كتب");
        assert_eq!(glyphs[0].form, Form::Initial);
        assert_eq!(glyphs[1].form, Form::Medial);
        assert_eq!(glyphs[2].form, Form::Final);
    }

    #[test]
    fn skips_tashkeel_without_losing_the_base_letter() {
        let glyphs = shape_text("مرحباً");
        assert_eq!(glyphs.len(), 5);
    }

    #[test]
    fn right_joining_variants_do_not_join_the_following_letter() {
        let glyphs = shape_text("بة");
        assert_eq!(glyphs[0].form, Form::Initial);
        assert_eq!(glyphs[1].form, Form::Final);
    }

    #[test]
    fn shapes_sovereign_word_with_contextual_forms_and_ta_marbuta() {
        let glyphs = shape_text("سيادة");
        assert_eq!(
            glyphs.iter().map(|glyph| glyph.character).collect::<Vec<_>>(),
            vec!['س', 'ي', 'ا', 'د', 'ة']
        );
        assert_eq!(
            glyphs.iter().map(|glyph| glyph.form).collect::<Vec<_>>(),
            vec![
                Form::Initial,
                Form::Medial,
                Form::Final,
                Form::Isolated,
                Form::Isolated,
            ]
        );
        assert_eq!(glyphs[1].bitmap[12], 0x24);
        assert_eq!(glyphs[1].bitmap[13], 0x24);
        assert_eq!(glyphs[4].bitmap[0], 0x24);
        assert_eq!(glyphs[4].bitmap[1], 0x24);
    }

    #[test]
    fn treats_alif_variants_as_the_same_base_glyph() {
        assert_eq!(glyph_forms('أ'), glyph_forms('ا'));
        assert_eq!(glyph_forms('إ'), glyph_forms('ا'));
    }
}
