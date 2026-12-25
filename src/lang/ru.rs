//! Russian support: folding, stop words and a Latin form of Cyrillic words.
//! Scripts are often described in Russian but named in Latin letters, so every
//! Cyrillic word is indexed twice: as written and in its Latin form.

pub const STOP_WORDS: &[&str] = &[
    "где",
    "чем",
    "как",
    "кто",
    "что",
    "для",
    "и",
    "в",
    "во",
    "на",
    "по",
    "с",
    "со",
    "из",
    "к",
    "о",
    "об",
    "от",
    "до",
    "не",
    "ли",
    "или",
    "его",
    "ее",
    "их",
    "это",
    "все",
    "при",
    "за",
    "у",
    "а",
    "то",
    "какой",
    "какая",
    "какие",
    "нужно",
    "надо",
    "найти",
    "скрипт",
    "скрипты",
    "файл",
    "файлы",
    "который",
    "делает",
    "делать",
];

pub const USAGE_MARKERS: &[&str] = &["Запуск:", "запуск:", "Запускать:"];

/// Folds letters that writers use interchangeably.
pub fn fold(c: char) -> char {
    if c == 'ё' { 'е' } else { c }
}

/// Latin form of a word; `None` when the word has no Cyrillic letters.
pub fn latin(word: &str) -> Option<String> {
    if !word.chars().any(|c| ('а'..='я').contains(&fold(c))) {
        return None;
    }
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        let mapped = match fold(c) {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'е' => "e",
            'ж' => "zh",
            'з' => "z",
            'и' => "i",
            'й' => "y",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "c",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "sch",
            'ъ' => "",
            'ы' => "y",
            'ь' => "",
            'э' => "e",
            'ю' => "yu",
            'я' => "ya",
            other => {
                out.push(other);
                continue;
            }
        };
        out.push_str(mapped);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_form_covers_digraphs_and_soft_signs() {
        assert_eq!(latin("карточки").as_deref(), Some("kartochki"));
        assert_eq!(latin("щель").as_deref(), Some("schel"));
        assert_eq!(latin("объём").as_deref(), Some("obem"));
        assert_eq!(latin("ё").as_deref(), Some("e"));
        assert_eq!(latin("report"), None);
    }

    #[test]
    fn russian_question_words_are_stop_words() {
        assert!(crate::lang::is_stop_word("где"));
        assert!(!crate::lang::is_stop_word("отчет"));
    }

    #[test]
    fn russian_question_finds_words_in_both_alphabets() {
        let terms = crate::text::query_terms("где сбор карточек", &Default::default());
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[1].exact, ["карто", "karto"]);
        assert_eq!(crate::text::index_text("Сбор карточек"), "сбор sbor карточек kartochek");
    }

    #[test]
    fn russian_usage_marker_is_recognised() {
        let meta = crate::extract::extract("py", "\"\"\"Собирает отчёт. Запуск: python report.py --all\"\"\"\n");
        assert_eq!(meta.usage, "python report.py --all");
        let meta = crate::extract::extract("sh", "# Ждёт сервер после его перезапуска. Перезапуск: вручную\n");
        assert_eq!(meta.usage, "");
    }

    #[test]
    fn synonyms_are_folded_like_questions() {
        let synonyms = std::collections::BTreeMap::from([("Счёт".to_string(), vec!["Расчёт".to_string()])]);
        let terms = crate::text::query_terms("счета", &synonyms);
        assert_eq!(terms[0].loose, ["расчет", "raschet"]);
    }
}
