//! Numerical, temporal, currency, percentage, and phone number normalization.
//!
//! Converts spelled-out spoken numbers into compact, standardized representations:
//! - Dates: "november twenty first" -> "November 21st", "january first twenty twenty six" -> "January 1, 2026"
//! - Currencies: "twenty dollars" -> "$20", "fifty cents" -> "$0.50", "ten million dollars" -> "$10,000,000"
//! - Percentages: "five percent" -> "5%", "zero point five percent" -> "0.5%"
//! - Times: "four thirty p m" -> "4:30 PM", "ten o'clock" -> "10:00"
//! - Phone numbers: "plus one eight hundred five five five zero one nine nine" -> "+1 800-555-0199"

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Formats an integer with thousands separator commas (e.g. 10000000 -> "10,000,000").
pub fn format_with_commas(mut n: i64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let negative = n < 0;
    if negative {
        n = -n;
    }
    let s = n.to_string();
    let mut result = String::new();
    let chars: Vec<char> = s.chars().rev().collect();
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(*ch);
    }
    if negative {
        result.push('-');
    }
    result.chars().rev().collect()
}

/// Returns the ordinal suffix ("st", "nd", "rd", "th") for a given number.
pub fn get_ordinal_suffix(n: i64) -> &'static str {
    let rem100 = (n % 100).abs();
    if (11..=13).contains(&rem100) {
        return "th";
    }
    match (n % 10).abs() {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    }
}

static ONES_MAP: LazyLock<HashMap<&'static str, i64>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("zero", 0);
    m.insert("one", 1);
    m.insert("two", 2);
    m.insert("three", 3);
    m.insert("four", 4);
    m.insert("five", 5);
    m.insert("six", 6);
    m.insert("seven", 7);
    m.insert("eight", 8);
    m.insert("nine", 9);
    m.insert("ten", 10);
    m.insert("eleven", 11);
    m.insert("twelve", 12);
    m.insert("thirteen", 13);
    m.insert("fourteen", 14);
    m.insert("fifteen", 15);
    m.insert("sixteen", 16);
    m.insert("seventeen", 17);
    m.insert("eighteen", 18);
    m.insert("nineteen", 19);
    m.insert("a", 1);
    m.insert("an", 1);
    m
});

static TENS_MAP: LazyLock<HashMap<&'static str, i64>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("twenty", 20);
    m.insert("thirty", 30);
    m.insert("forty", 40);
    m.insert("fifty", 50);
    m.insert("sixty", 60);
    m.insert("seventy", 70);
    m.insert("eighty", 80);
    m.insert("ninety", 90);
    m
});

static ORDINALS_MAP: LazyLock<HashMap<&'static str, i64>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("first", 1);
    m.insert("second", 2);
    m.insert("third", 3);
    m.insert("fourth", 4);
    m.insert("fifth", 5);
    m.insert("sixth", 6);
    m.insert("seventh", 7);
    m.insert("eighth", 8);
    m.insert("ninth", 9);
    m.insert("tenth", 10);
    m.insert("eleventh", 11);
    m.insert("twelfth", 12);
    m.insert("thirteenth", 13);
    m.insert("fourteenth", 14);
    m.insert("fifteenth", 15);
    m.insert("sixteenth", 16);
    m.insert("seventeenth", 17);
    m.insert("eighteenth", 18);
    m.insert("nineteenth", 19);
    m.insert("twentieth", 20);
    m.insert("twenty-first", 21);
    m.insert("twenty first", 21);
    m.insert("twenty-second", 22);
    m.insert("twenty second", 22);
    m.insert("twenty-third", 23);
    m.insert("twenty third", 23);
    m.insert("twenty-fourth", 24);
    m.insert("twenty fourth", 24);
    m.insert("twenty-fifth", 25);
    m.insert("twenty fifth", 25);
    m.insert("twenty-sixth", 26);
    m.insert("twenty sixth", 26);
    m.insert("twenty-seventh", 27);
    m.insert("twenty seventh", 27);
    m.insert("twenty-eighth", 28);
    m.insert("twenty eighth", 28);
    m.insert("twenty-ninth", 29);
    m.insert("twenty ninth", 29);
    m.insert("thirtieth", 30);
    m.insert("thirty-first", 31);
    m.insert("thirty first", 31);
    m
});

static MONTHS: &[(&str, i32)] = &[
    ("january", 1),
    ("february", 2),
    ("march", 3),
    ("april", 4),
    ("may", 5),
    ("june", 6),
    ("july", 7),
    ("august", 8),
    ("september", 9),
    ("october", 10),
    ("november", 11),
    ("december", 12),
];

static DIGIT_WORDS_MAP: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("zero", "0");
    m.insert("oh", "0");
    m.insert("one", "1");
    m.insert("two", "2");
    m.insert("three", "3");
    m.insert("four", "4");
    m.insert("five", "5");
    m.insert("six", "6");
    m.insert("seven", "7");
    m.insert("eight", "8");
    m.insert("nine", "9");
    m
});

static RE_DATE: LazyLock<Regex> = LazyLock::new(|| {
    let months_regex = MONTHS
        .iter()
        .map(|(m, _)| *m)
        .collect::<Vec<_>>()
        .join("|");

    let day_pattern = r"(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|eighteenth|nineteenth|twentieth|twenty[\s-]first|twenty[\s-]second|twenty[\s-]third|twenty[\s-]fourth|twenty[\s-]fifth|twenty[\s-]sixth|twenty[\s-]seventh|twenty[\s-]eighth|twenty[\s-]ninth|thirtieth|thirty[\s-]first|\d{1,2}(?:st|nd|rd|th)?)";
    let year_pattern = r"(?:twenty\s+(?:twenty[\s-](?:one|two|three|four|five|six|seven|eight|nine)|twenty|one|two|three|four|five|six|seven|eight|nine)|\d{4})";

    let pattern = format!(
        r"(?i)\b({months})\s+({day_pattern})(?:,\s*|\s+)({year_pattern})\b|\b({months})\s+({day_pattern})\b",
        months = months_regex,
        day_pattern = day_pattern,
        year_pattern = year_pattern
    );

    Regex::new(&pattern).unwrap()
});

static RE_COMPOUND_CURRENCY: LazyLock<Regex> = LazyLock::new(|| {
    let num_word_token = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|million|billion|and|a|an)";
    let num_val_pattern = format!(r"(?:\d+(?:\.\d+)?|{num}(?:[\s-]{num})*)", num = num_word_token);
    let pattern = format!(
        r"(?i)\b({})\s*(dollars?|euros?|pounds?|bucks?)\s+(?:and\s+)?({})\s*(cents?|pence|p)\b",
        num_val_pattern, num_val_pattern
    );
    Regex::new(&pattern).unwrap()
});

static RE_CARDINAL_SCALE: LazyLock<Regex> = LazyLock::new(|| {
    let base_num = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|a|an)";
    let scale_word = r"(?:hundred|thousand|million|billion)";
    let pattern = format!(
        r"(?i)\b((?:{base}\s+)*(?:{scale})(?:\s+(?:and\s+)?(?:{base}|{scale}))*)\b",
        base = base_num,
        scale = scale_word
    );
    Regex::new(&pattern).unwrap()
});

static RE_CURRENCY: LazyLock<Regex> = LazyLock::new(|| {
    let num_word_token = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|million|billion|point|and|a|an)";
    let num_val_pattern = format!(r"(?:\d+(?:\.\d+)?|{num}(?:[\s-]{num})*)", num = num_word_token);
    let pattern = format!(
        r"(?i)\b({})\s*(dollars?|cents?|euros?|pounds?|bucks?)\b",
        num_val_pattern
    );
    Regex::new(&pattern).unwrap()
});

static RE_PERCENT: LazyLock<Regex> = LazyLock::new(|| {
    let num_word_token = r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|million|billion|point|a|an)";
    let num_val_pattern = format!(r"(?:\d+(?:\.\d+)?|{num}(?:[\s-]{num})*)", num = num_word_token);
    let pattern = format!(r"(?i)\b({})\s*percent\b", num_val_pattern);
    Regex::new(&pattern).unwrap()
});

static RE_PHONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:plus\s+one\s+)?(?:eight\s+hundred|\d|zero|oh|one|two|three|four|five|six|seven|eight|nine)(?:[\s-]*(?:eight\s+hundred|\d|zero|oh|one|two|three|four|five|six|seven|eight|nine)){6,11}").unwrap()
});

static RE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\s*[:\s]\s*(\d{2}|fifteen|thirty|forty-five|forty five)?\s*(p\s*\.?\s*m\.?|a\s*\.?\s*m\.?|pm|am|o'clock)\b").unwrap()
});

/// Converts spelled-out English number words into an integer.
pub fn words_to_int(text: &str) -> Option<i64> {
    let clean = text.to_lowercase().replace('-', " ");
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut valid = false;

    for token in tokens {
        if token == "and" {
            continue;
        }
        if let Some(&val) = ONES_MAP.get(token) {
            current += val;
            valid = true;
        } else if let Some(&val) = TENS_MAP.get(token) {
            current += val;
            valid = true;
        } else if let Some(&val) = ORDINALS_MAP.get(token) {
            current += val;
            valid = true;
        } else if token == "hundred" {
            current = (if current != 0 { current } else { 1 }) * 100;
            valid = true;
        } else if token == "thousand" {
            total += (if current != 0 { current } else { 1 }) * 1_000;
            current = 0;
            valid = true;
        } else if token == "million" {
            total += (if current != 0 { current } else { 1 }) * 1_000_000;
            current = 0;
            valid = true;
        } else if token == "billion" {
            total += (if current != 0 { current } else { 1 }) * 1_000_000_000;
            current = 0;
            valid = true;
        } else {
            return None;
        }
    }

    if valid {
        Some(total + current)
    } else {
        None
    }
}

/// Normalizes phone numbers, dates, currencies, percentages, times, and standalone cardinal numbers.
pub fn format_numbers_and_dates(mut text: String) -> String {
    // 1. Phone numbers (MUST run before general numbers to avoid fragmenting sequences)
    text = format_phone_numbers(&text);

    // 2. Dates
    text = format_dates(&text);

    // 3. Currencies
    text = format_currencies(&text);

    // 4. Percentages
    text = format_percentages(&text);

    // 5. Times
    text = format_times(&text);

    // 6. Standalone Cardinal Numbers
    text = format_cardinal_numbers(&text);

    text
}

/// Normalizes spoken phone sequences like "five five five one two three four" -> "555-1234"
fn format_phone_numbers(text: &str) -> String {
    RE_PHONE
        .replace_all(text, |caps: &regex::Captures| {
            let raw = caps[0].to_lowercase();
            let has_plus = raw.contains("plus one") || raw.contains("+1");
            let normalized = raw.replace("eight hundred", "800");

            let mut digits = String::new();
            for word in normalized.split_whitespace() {
                if word == "800" {
                    digits.push_str("800");
                } else if let Some(&d) = DIGIT_WORDS_MAP.get(word) {
                    digits.push_str(d);
                } else if word.chars().all(|c| c.is_ascii_digit()) {
                    digits.push_str(word);
                }
            }

            match digits.len() {
                7 => format!("{}-{}", &digits[0..3], &digits[3..7]),
                10 => format!("{}-{}-{}", &digits[0..3], &digits[3..6], &digits[6..10]),
                11 if digits.starts_with('1') => {
                    let prefix = if has_plus { "+1 " } else { "1-" };
                    format!(
                        "{}{}-{}-{}",
                        prefix,
                        &digits[1..4],
                        &digits[4..7],
                        &digits[7..11]
                    )
                }
                _ => caps[0].to_string(),
            }
        })
        .into_owned()
}

/// Normalizes spoken dates like "november twenty first" -> "November 21st", "january first twenty twenty six" -> "January 1, 2026"
fn format_dates(text: &str) -> String {
    RE_DATE
        .replace_all(text, |caps: &regex::Captures| {
            let (month_raw, day_raw, year_raw) = if caps.get(1).is_some() {
                (
                    caps.get(1).map(|m| m.as_str()),
                    caps.get(2).map(|m| m.as_str()),
                    caps.get(3).map(|m| m.as_str()),
                )
            } else {
                (
                    caps.get(4).map(|m| m.as_str()),
                    caps.get(5).map(|m| m.as_str()),
                    None,
                )
            };

            let month_str = match month_raw {
                Some(m) => {
                    let mut chars = m.chars();
                    match chars.next() {
                        None => String::new(),
                        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                    }
                }
                None => return caps[0].to_string(),
            };

            let day_clean = day_raw.unwrap_or("").trim().to_lowercase();
            let day_num = if let Some(&num) = ORDINALS_MAP.get(day_clean.as_str()) {
                Some(num)
            } else {
                let day_dashed = day_clean.replace('-', " ");
                if let Some(&num) = ORDINALS_MAP.get(day_dashed.as_str()) {
                    Some(num)
                } else if let Some(num) = words_to_int(&day_clean) {
                    if (1..=31).contains(&num) {
                        Some(num)
                    } else {
                        None
                    }
                } else {
                    let digits: String = day_clean.chars().filter(|c| c.is_ascii_digit()).collect();
                    digits.parse::<i64>().ok()
                }
            };

            let formatted_day = match day_num {
                Some(num) => {
                    if year_raw.is_some() {
                        num.to_string()
                    } else {
                        format!("{}{}", num, get_ordinal_suffix(num))
                    }
                }
                None => day_clean,
            };

            if let Some(yr_str) = year_raw {
                let yr_clean = yr_str.trim().to_lowercase();
                let year_num = if yr_clean.contains("twenty") {
                    let parts: Vec<&str> = yr_clean.split_whitespace().collect();
                    if parts.len() >= 2 {
                        let p1 = words_to_int(parts[0]);
                        let p2 = words_to_int(&parts[1..].join(" "));
                        if let (Some(c1), Some(c2)) = (p1, p2) {
                            Some(c1 * 100 + c2)
                        } else {
                            None
                        }
                    } else {
                        words_to_int(&yr_clean)
                    }
                } else {
                    words_to_int(&yr_clean)
                };

                let final_year = match year_num {
                    Some(y) => y.to_string(),
                    None => {
                        let digits: String = yr_clean.chars().filter(|c| c.is_ascii_digit()).collect();
                        if !digits.is_empty() {
                            digits
                        } else {
                            yr_str.to_string()
                        }
                    }
                };

                format!("{} {}, {}", month_str, formatted_day, final_year)
            } else {
                format!("{} {}", month_str, formatted_day)
            }
        })
        .into_owned()
}

/// Normalizes compound currencies like "three hundred dollars and fifty cents" -> "$300.50"
fn format_compound_currencies(text: &str) -> String {
    RE_COMPOUND_CURRENCY
        .replace_all(text, |caps: &regex::Captures| {
            let maj_raw = caps[1].trim().to_lowercase();
            let unit = caps[2].to_lowercase();
            let min_raw = caps[3].trim().to_lowercase();

            let maj_val = if let Ok(n) = maj_raw.parse::<i64>() {
                Some(n)
            } else {
                words_to_int(&maj_raw)
            };

            let min_val = if let Ok(n) = min_raw.parse::<i64>() {
                Some(n)
            } else {
                words_to_int(&min_raw)
            };

            if let (Some(maj), Some(min)) = (maj_val, min_val) {
                let symbol = if unit.contains("dollar") || unit.contains("buck") {
                    "$"
                } else if unit.contains("euro") {
                    "€"
                } else if unit.contains("pound") {
                    "£"
                } else {
                    "$"
                };

                if min < 100 {
                    format!("{}{}.{:02}", symbol, format_with_commas(maj), min)
                } else {
                    caps[0].to_string()
                }
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

/// Normalizes spoken currencies like "twenty dollars" -> "$20", "fifty cents" -> "$0.50", "ten million dollars" -> "$10,000,000"
fn format_currencies(text: &str) -> String {
    let compound_cleaned = format_compound_currencies(text);
    RE_CURRENCY
        .replace_all(&compound_cleaned, |caps: &regex::Captures| {
            let val_raw = caps[1].trim().to_lowercase();
            let unit = caps[2].to_lowercase();

            let mut prefix = "";
            let mut val_str = val_raw.as_str();
            if let Some(rest) = val_str.strip_prefix("a ") {
                let first_word = rest.split_whitespace().next().unwrap_or("");
                if !matches!(first_word, "hundred" | "thousand" | "million" | "billion") {
                    prefix = "a ";
                    val_str = rest;
                }
            } else if let Some(rest) = val_str.strip_prefix("an ") {
                let first_word = rest.split_whitespace().next().unwrap_or("");
                if !matches!(first_word, "hundred" | "thousand" | "million" | "billion") {
                    prefix = "an ";
                    val_str = rest;
                }
            }

            let val_opt = if let Ok(n) = val_str.parse::<i64>() {
                Some((n as f64, true))
            } else if let Ok(f) = val_str.parse::<f64>() {
                Some((f, false))
            } else if let Some(n) = words_to_int(val_str) {
                Some((n as f64, true))
            } else {
                None
            };

            if let Some((val, is_int)) = val_opt {
                let formatted = if unit.contains("dollar") || unit.contains("buck") {
                    if is_int {
                        format!("${}", format_with_commas(val as i64))
                    } else {
                        format!("${:.2}", val)
                    }
                } else if unit.contains("cent") {
                    format!("${:.2}", val / 100.0)
                } else if unit.contains("euro") {
                    if is_int {
                        format!("€{}", format_with_commas(val as i64))
                    } else {
                        format!("€{:.2}", val)
                    }
                } else if unit.contains("pound") {
                    if is_int {
                        format!("£{}", format_with_commas(val as i64))
                    } else {
                        format!("£{:.2}", val)
                    }
                } else {
                    caps[0].to_string()
                };
                format!("{}{}", prefix, formatted)
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

/// Normalizes spoken percentages like "five percent" -> "5%", "zero point five percent" -> "0.5%"
fn format_percentages(text: &str) -> String {
    RE_PERCENT
        .replace_all(text, |caps: &regex::Captures| {
            let val_raw = caps[1].trim().to_lowercase();
            if val_raw.chars().all(|c| c.is_ascii_digit() || c == '.') {
                return format!("{}%", val_raw);
            }
            if val_raw.contains("point") {
                let parts: Vec<&str> = val_raw.split("point").collect();
                let whole = words_to_int(parts[0].trim()).unwrap_or(0);
                let dec_words: Vec<&str> = parts[1].split_whitespace().collect();
                let dec_digits: String = dec_words
                    .iter()
                    .map(|&w| *DIGIT_WORDS_MAP.get(w).unwrap_or(&w))
                    .collect();
                return format!("{}.{}%", whole, dec_digits);
            }
            if let Some(val) = words_to_int(&val_raw) {
                return format!("{}%", val);
            }
            caps[0].to_string()
        })
        .into_owned()
}

/// Normalizes spoken times like "four thirty p m" -> "4:30 PM", "ten o'clock" -> "10:00"
fn format_times(text: &str) -> String {
    RE_TIME
        .replace_all(text, |caps: &regex::Captures| {
            let hour_raw = caps[1].to_lowercase();
            let min_raw = caps.get(2).map(|m| m.as_str());
            let ampm_raw = caps[3].to_lowercase().replace('.', "").replace(' ', "");

            let hour = if let Some(&h) = ONES_MAP.get(hour_raw.as_str()) {
                h
            } else if let Ok(h) = hour_raw.parse::<i64>() {
                h
            } else {
                return caps[0].to_string();
            };

            let mut minute = "00".to_string();
            if let Some(m_str) = min_raw {
                let m_clean = m_str.trim().to_lowercase();
                if m_clean == "thirty" || m_clean == "30" {
                    minute = "30".to_string();
                } else if m_clean == "fifteen" || m_clean == "15" {
                    minute = "15".to_string();
                } else if m_clean == "forty-five" || m_clean == "forty five" || m_clean == "45" {
                    minute = "45".to_string();
                } else if let Ok(m_num) = m_clean.parse::<i64>() {
                    minute = format!("{:02}", m_num);
                } else if let Some(m_num) = words_to_int(&m_clean) {
                    minute = format!("{:02}", m_num);
                }
            }

            let ampm = match ampm_raw.as_str() {
                "pm" | "p" => "PM",
                "am" | "a" => "AM",
                s if s.contains("clock") => "",
                _ => "",
            };

            if ampm.is_empty() {
                format!("{}:{}", hour, minute)
            } else {
                format!("{}:{} {}", hour, minute, ampm)
            }
        })
        .into_owned()
}

/// Normalizes standalone cardinal number phrases like "three hundred" -> "300".
fn format_cardinal_numbers(text: &str) -> String {
    RE_CARDINAL_SCALE
        .replace_all(text, |caps: &regex::Captures| {
            let phrase = caps[1].trim().to_lowercase();
            if let Some(val) = words_to_int(&phrase) {
                format_with_commas(val)
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compound_currency_formatting() {
        assert_eq!(
            format_numbers_and_dates("the total is three hundred dollars and fifty cents".to_string()),
            "the total is $300.50"
        );
        assert_eq!(
            format_numbers_and_dates("that will be twenty dollars and five cents please".to_string()),
            "that will be $20.05 please"
        );
    }

    #[test]
    fn test_cardinal_number_formatting() {
        assert_eq!(
            format_numbers_and_dates("we have three hundred participants registered".to_string()),
            "we have 300 participants registered"
        );
        assert_eq!(
            format_numbers_and_dates("the cost is three hundred and fifty points".to_string()),
            "the cost is 350 points"
        );
        assert_eq!(
            format_numbers_and_dates("they sold two thousand five hundred units".to_string()),
            "they sold 2,500 units"
        );
    }

    #[test]
    fn test_date_formatting() {
        assert_eq!(
            format_numbers_and_dates("the kickoff is on november twenty first".to_string()),
            "the kickoff is on November 21st"
        );
        assert_eq!(
            format_numbers_and_dates("our launch date is january first twenty twenty six".to_string()),
            "our launch date is January 1, 2026"
        );
        assert_eq!(
            format_numbers_and_dates("scheduled for march third, twenty twenty five".to_string()),
            "scheduled for March 3, 2025"
        );
    }

    #[test]
    fn test_currency_formatting() {
        assert_eq!(
            format_numbers_and_dates("the subscription is twenty dollars per month".to_string()),
            "the subscription is $20 per month"
        );
        assert_eq!(
            format_numbers_and_dates("each unit costs fifty cents, total five hundred euros".to_string()),
            "each unit costs $0.50, total €500"
        );
        assert_eq!(
            format_numbers_and_dates("they raised ten million dollars in series a".to_string()),
            "they raised $10,000,000 in series a"
        );
    }

    #[test]
    fn test_percent_formatting() {
        assert_eq!(
            format_numbers_and_dates("the interest rate increased by five percent".to_string()),
            "the interest rate increased by 5%"
        );
        assert_eq!(
            format_numbers_and_dates("error margin is zero point five percent".to_string()),
            "error margin is 0.5%"
        );
    }

    #[test]
    fn test_time_formatting() {
        assert_eq!(
            format_numbers_and_dates("let's do the sync at four thirty p m".to_string()),
            "let's do the sync at 4:30 PM"
        );
        assert_eq!(
            format_numbers_and_dates("breakfast is served until ten o'clock".to_string()),
            "breakfast is served until 10:00"
        );
    }

    #[test]
    fn test_phone_formatting() {
        assert_eq!(
            format_numbers_and_dates("you can reach support at five five five one two three four".to_string()),
            "you can reach support at 555-1234"
        );
        assert_eq!(
            format_numbers_and_dates("call our toll-free line at plus one eight hundred five five five zero one nine nine".to_string()),
            "call our toll-free line at +1 800-555-0199"
        );
    }
}
