//! Makes names chosen by other programs safe to show.

const MAX_LABEL: usize = 120;
/// Windows paths can be longer than names, and their end matters most.
const MAX_PATH: usize = 1000;

/// Makes hidden characters visible and shortens very long names.
///
/// A program can put invisible characters in its name to look like another one. For
/// example, U+202E reverses the text after it. We show such characters as `[U+202E]`.
/// This doesn't escape HTML: the interface only ever shows names as plain text.
pub fn safe_label(name: &str) -> String {
    clean(name, MAX_LABEL)
}

/// The same as [`safe_label`], with room for a full path.
pub fn safe_path(path: &str) -> String {
    clean(path, MAX_PATH)
}

fn clean(name: &str, max_chars: usize) -> String {
    let mut label = String::new();
    let text = name.trim_matches(' ');
    // A space at either end is easy to miss, and `demo.exe ` is not `demo.exe`.
    let start = name.len() - name.trim_start_matches(' ').len();
    let inside = start..start + text.len();
    for (index, (position, character)) in name.char_indices().enumerate() {
        if index == max_chars {
            label.push('…');
            break;
        }
        if is_hidden(character) || !inside.contains(&position) {
            label.push_str(&format!("[U+{:04X}]", u32::from(character)));
        } else {
            label.push(character);
        }
    }
    label
}

fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(character,
            '\u{00AD}' // soft hyphen
            | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{180B}'..='\u{180F}' | '\u{3164}' | '\u{FFA0}'
            | '\u{17B4}'..='\u{17B5}' // invisible Khmer vowels
            | '\u{FE00}'..='\u{FE0F}' // variation selectors
            | '\u{200B}'..='\u{200F}' // zero-width characters and direction marks
            | '\u{2028}'..='\u{202E}' // line separators and direction changes
            | '\u{2060}'..='\u{206F}' // invisible operators and direction isolates
            | '\u{2800}' // blank braille pattern
            | '\u{FEFF}' // byte order mark
            | '\u{FFF9}'..='\u{FFFB}' // annotation marks
            | '\u{FFFE}'..='\u{FFFF}' // not characters, and not allowed in notifications
            | '\u{E0000}'..='\u{E01EF}' // invisible tags and variation selectors
        )
}

#[cfg(test)]
mod tests {
    use super::safe_label;

    #[test]
    fn leaves_normal_names_alone() {
        for name in ["demo.exe", "मुखबिर.exe", "日本語 app.exe", "<b>&\"'.exe"] {
            assert_eq!(safe_label(name), name);
        }
    }

    #[test]
    fn makes_hidden_characters_visible() {
        assert_eq!(safe_label("a\u{202E}b"), "a[U+202E]b");
        assert_eq!(safe_label("a\u{200B}b"), "a[U+200B]b");
        assert_eq!(safe_label("a\nb"), "a[U+000A]b");
        assert_eq!(safe_label("a\u{FFFF}b"), "a[U+FFFF]b");
        assert_eq!(safe_label(" a b "), "[U+0020]a b[U+0020]");
        assert_eq!(safe_label(" "), "[U+0020]");
        assert_eq!(safe_label("a\u{17B4}b"), "a[U+17B4]b");
        assert_eq!(safe_label("a\u{180B}b"), "a[U+180B]b");
        assert_eq!(safe_label("a\u{180F}b"), "a[U+180F]b");
        assert_eq!(safe_label("a\u{2800}b"), "a[U+2800]b");
        assert_eq!(safe_label("a\u{FE0F}b"), "a[U+FE0F]b");
        assert_eq!(safe_label("a\u{FFF9}b"), "a[U+FFF9]b");
        assert_eq!(safe_label("a\u{E0100}b"), "a[U+E0100]b");
    }

    #[test]
    fn shortens_very_long_names() {
        let label = safe_label(&"é".repeat(5000));
        assert_eq!(label.chars().count(), 121);
        assert!(label.ends_with('…'));
    }
}
