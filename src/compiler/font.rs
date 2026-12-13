//! Arabic bitmap font for the Burhan VGA Mode 13h renderer.
//!
//! The 8x16 glyphs are rasterized from GNU Unifont 15.1.01 Arabic presentation forms.
//! This file's font data was adapted on 2026-12-13; see `UNIFONT-NOTICE.txt`.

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
    joining: JoiningKind,
    forms: [u128; 4],
}

/// The 28 Arabic alphabet letters plus hamza as an independent glyph.
pub const ARABIC_LETTERS: [char; 29] = [
    'ء', 'ا', 'ب', 'ت', 'ث', 'ج', 'ح', 'خ', 'د', 'ذ', 'ر', 'ز', 'س', 'ش', 'ص', 'ض', 'ط', 'ظ', 'ع',
    'غ', 'ف', 'ق', 'ك', 'ل', 'م', 'ن', 'ه', 'و', 'ي',
];

const UNIFONT_GLYPHS: [BaseGlyph; 30] = [
    BaseGlyph {
        character: '\u{0621}',
        joining: JoiningKind::NonJoining,
        forms: [
            0x000000000000001C203C102000000000,
            0x000000000000001C203C102000000000,
            0x000000000000001C203C102000000000,
            0x000000000000001C203C102000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0627}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x00000008080808080808080000000000,
            0x000000202020202020201F0000000000,
            0x00000008080808080808080000000000,
            0x000000202020202020201F0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0628}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000000000422423C0000080000,
            0x000000000000000422423F0000080000,
            0x00000000000000080404FC0000100000,
            0x00000000000000080404FF0000100000,
        ],
    },
    BaseGlyph {
        character: '\u{062A}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000001400000422423C0000000000,
            0x000000001400000422423F0000000000,
            0x00000000280000080404F80000000000,
            0x00000000280000080404FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{062B}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000010002400000422423C0000000000,
            0x000010002400000422423F0000000000,
            0x00002000480000080404F80000000000,
            0x00002000480000080404FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{062C}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000000000000007E1020404840221C,
            0x00000000000000007E1423404840211E,
            0x00000000000000003806FE0010000000,
            0x00000000000000003806FF0010000000,
        ],
    },
    BaseGlyph {
        character: '\u{062D}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000000000000007E1020404040221C,
            0x00000000000000007E1423404040211E,
            0x0000000000000000700CFC0000000000,
            0x0000000000000000700CFF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{062E}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000000001000007E1020404040221C,
            0x00000000001000007E1423404040211E,
            0x0000000000200000700CFC0000000000,
            0x0000000000200000700CFF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{062F}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x000000000000080402427C0000000000,
            0x000000000000080402427F0000000000,
            0x000000000000080402427C0000000000,
            0x000000000000080402427F0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0630}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x000000002000080402427C0000000000,
            0x000000002000080402427F0000000000,
            0x000000002000080402427C0000000000,
            0x000000002000080402427F0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0631}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x00000000000000000402020204483000,
            0x00000000000000000402030204483000,
            0x00000000000000000402020204483000,
            0x00000000000000000402030204483000,
        ],
    },
    BaseGlyph {
        character: '\u{0632}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x00000000001000000402020204483000,
            0x00000000001000000402030204483000,
            0x00000000001000000402020204483000,
            0x00000000001000000402030204483000,
        ],
    },
    BaseGlyph {
        character: '\u{0633}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000000000115155E4848300000,
            0x000000000000000115155F4848300000,
            0x00000000000000022A2AFC0000000000,
            0x00000000000000022A2AFF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0634}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000008001200000115155E48483000,
            0x000000080012000115155F4848300000,
            0x00000010002400022A2AFC0000000000,
            0x00000010002400022A2AFF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0635}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000000000006194E4848300000,
            0x000000000000000006194F4848300000,
            0x00000000000000000C52FC0000000000,
            0x00000000000000000C52FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0636}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000004000006194E4848300000,
            0x000000000004000006194F4848300000,
            0x00000000000800000C52FC0000000000,
            0x00000000000800000C52FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0637}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000202020202C32227C0000000000,
            0x000000202020202C32227F0000000000,
            0x000000202020202C3222FC0000000000,
            0x000000202020202C3222FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0638}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000202420202C32227C0000000000,
            0x000000202420202C32227F0000000000,
            0x000000202420202C3222FC0000000000,
            0x000000202420202C3222FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0639}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000000001824201C204040423C,
            0x000000000000000030301F204040423C,
            0x00000000000000182420FE0000000000,
            0x00000000000000181808F70000000000,
        ],
    },
    BaseGlyph {
        character: '\u{063A}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000800001824201C204040423C,
            0x000000000010000030301F204040423C,
            0x00000000080000182420FE0000000000,
            0x00000000080000181808F70000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0641}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x0000000800060A0642423C0000000000,
            0x0000000800060A0642423F0000000000,
            0x0000001000003824140CF80000000000,
            0x0000001000003824140CFB0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0642}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000002400001C120A264244380000,
            0x000000002400001C120A274244380000,
            0x0000004800003824140CF80000000000,
            0x0000004800003824140CFB0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0643}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000020A120A2242423C0000000000,
            0x000000020A120A2242423F0000000000,
            0x00000004081020403C02FE0000000000,
            0x00000004081020403C02FF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0644}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000020202020202224242443C0000,
            0x000000020202020202234242443C0000,
            0x00000004040404040404F80000000000,
            0x00000004040404040404FB0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0645}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000000000000001C061E2020202020,
            0x00000000000000001C061F2020202020,
            0x00000000000000081432EE0000000000,
            0x00000000000000081432EF0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0646}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x00000000001000000422424244380000,
            0x00000000001000000422434244380000,
            0x00000000100000080404F80000000000,
            0x00000000100000080404FB0000000000,
        ],
    },
    BaseGlyph {
        character: '\u{0647}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x000000000000101824243C0000000000,
            0x0000000004040C14243C070000000000,
            0x000000000010083C2A3AF60000000000,
            0x000000000000000C1414FF140C000000,
        ],
    },
    BaseGlyph {
        character: '\u{0648}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x000000000000000C12121E0204483000,
            0x000000000000000C12121F0204483000,
            0x000000000000000C12121E0204483000,
            0x000000000000000C12121F0204483000,
        ],
    },
    BaseGlyph {
        character: '\u{064A}',
        joining: JoiningKind::DualJoining,
        forms: [
            0x0000000000000000044A4844423C0028,
            0x000000000000000000004344423C0028,
            0x00000000000000080804F80028000000,
            0x00000000000000080804FB0028000000,
        ],
    },
    BaseGlyph {
        character: '\u{0629}',
        joining: JoiningKind::RightJoining,
        forms: [
            0x000000002400101824243C0000000000,
            0x0000001200040C14243C070000000000,
            0x000000002400101824243C0000000000,
            0x0000001200040C14243C070000000000,
        ],
    },
];

const FALLBACK_BITMAP: u128 = 0x7E425A5A5A427E007E425A5A5A427E00;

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
    let normalized = normalize_arabic(character);
    UNIFONT_GLYPHS
        .iter()
        .copied()
        .find(|glyph| glyph.character == normalized)
}

fn glyph_forms_from_data(forms: [u128; 4]) -> GlyphForms {
    GlyphForms {
        isolated: forms[0].to_be_bytes(),
        final_form: forms[1].to_be_bytes(),
        initial: forms[2].to_be_bytes(),
        medial: forms[3].to_be_bytes(),
    }
}

pub fn glyph_forms(character: char) -> GlyphForms {
    if character == '>' {
        let chevron = [
            0x00, 0x00, 0x80, 0x40, 0x20, 0x10, 0x20, 0x40, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ];
        return GlyphForms {
            isolated: chevron,
            final_form: chevron,
            initial: chevron,
            medial: chevron,
        };
    }

    if character == ' ' {
        return GlyphForms {
            isolated: [0; 16],
            final_form: [0; 16],
            initial: [0; 16],
            medial: [0; 16],
        };
    }

    base_glyph(character)
        .map(|glyph| glyph_forms_from_data(glyph.forms))
        .unwrap_or_else(|| glyph_forms_from_data([FALLBACK_BITMAP; 4]))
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
    base_glyph(character).is_some_and(|glyph| glyph.joining != JoiningKind::NonJoining)
}

fn can_connect_to_next(character: char) -> bool {
    // These Arabic variants only connect to the preceding letter.
    if matches!(character, 'أ' | 'إ' | 'آ' | 'ؤ' | 'ة' | 'ى') {
        return false;
    }
    base_glyph(character).is_some_and(|glyph| glyph.joining == JoiningKind::DualJoining)
}

/// Bit 0: can join to a preceding letter; bit 1: can join to a following letter.
pub fn joining_flags(character: char) -> u8 {
    let can_previous = can_connect_to_previous(character);
    let can_next = can_connect_to_next(character);
    u8::from(can_previous) | (u8::from(can_next) << 1)
}

pub fn shape_text(text: &str) -> Vec<ShapedGlyph> {
    let characters: Vec<char> = text
        .chars()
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
            assert_ne!(forms.isolated, glyph_forms('?').isolated);
        }
        assert_ne!(glyph_forms('ة').isolated, glyph_forms('?').isolated);
    }

    #[test]
    fn provides_contextual_forms_for_dual_joining_letters() {
        let forms = glyph_forms('ب');
        assert_ne!(forms.isolated, forms.final_form);
        assert_ne!(forms.isolated, forms.initial);
        assert_ne!(forms.medial, forms.isolated);
    }

    #[test]
    fn preserves_distinct_dots_and_native_contextual_forms() {
        assert_ne!(glyph_forms('ب').isolated, glyph_forms('ت').isolated);
        assert_ne!(glyph_forms('ت').isolated, glyph_forms('ث').isolated);
        assert_ne!(glyph_forms('س').isolated, glyph_forms('ش').isolated);
        assert_ne!(glyph_forms('ب').initial, glyph_forms('ب').isolated);
        assert_ne!(glyph_forms('ب').medial, glyph_forms('ب').final_form);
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
            glyphs
                .iter()
                .map(|glyph| glyph.character)
                .collect::<Vec<_>>(),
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
            glyphs
                .iter()
                .map(|glyph| glyph.character)
                .collect::<Vec<_>>(),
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
        assert_ne!(glyphs[1].bitmap, glyph_forms('ي').isolated);
        assert_ne!(glyphs[4].bitmap, glyph_forms('ة').final_form);
        assert!(glyphs[4].bitmap[4] & 0x24 != 0);
    }

    #[test]
    fn treats_alif_variants_as_the_same_base_glyph() {
        assert_eq!(glyph_forms('أ'), glyph_forms('ا'));
        assert_eq!(glyph_forms('إ'), glyph_forms('ا'));
    }
}
