"""
Wispr Flow Clone - Tier 1 Deterministic Post-Processing Engine
=============================================================
High-performance, deterministic rule and regex engine (<10ms)
Handles:
  1. Token masking for URLs and special dictionary entries
  2. Spoken punctuation normalization
  3. Whitespace & punctuation pre-cleaning
  4. Numerical & temporal formatting (dates, currencies, phones, percentages, times)
  5. Disfluency & stutter filtering
  6. Sentence capitalization & final token unmasking
"""

import re
import datetime
import time
from typing import Dict, List, Tuple, Optional, Any

# Number word mappings
ONES = {
    "zero": 0, "one": 1, "two": 2, "three": 3, "four": 4,
    "five": 5, "six": 6, "seven": 7, "eight": 8, "nine": 9,
    "ten": 10, "eleven": 11, "twelve": 12, "thirteen": 13,
    "fourteen": 14, "fifteen": 15, "sixteen": 16, "seventeen": 17,
    "eighteen": 18, "nineteen": 19, "a": 1, "an": 1
}

TENS = {
    "twenty": 20, "thirty": 30, "forty": 40, "fifty": 50,
    "sixty": 60, "seventy": 70, "eighty": 80, "ninety": 90
}

ORDINALS = {
    "first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5,
    "sixth": 6, "seventh": 7, "eighth": 8, "ninth": 9, "tenth": 10,
    "eleventh": 11, "twelfth": 12, "thirteenth": 13, "fourteenth": 14,
    "fifteenth": 15, "sixteenth": 16, "seventeenth": 17, "eighteenth": 18,
    "nineteenth": 19, "twentieth": 20, "twenty-first": 21, "twenty first": 21,
    "twenty-second": 22, "twenty second": 22, "twenty-third": 23, "twenty third": 23,
    "twenty-fourth": 24, "twenty fourth": 24, "twenty-fifth": 25, "twenty fifth": 25,
    "twenty-sixth": 26, "twenty sixth": 26, "twenty-seventh": 27, "twenty seventh": 27,
    "twenty-eighth": 28, "twenty eighth": 28, "twenty-ninth": 29, "twenty ninth": 29,
    "thirtieth": 30, "thirty-first": 31, "thirty first": 31
}

MONTH_MAP = {
    "january": 1, "february": 2, "march": 3, "april": 4, "may": 5, "june": 6,
    "july": 7, "august": 8, "september": 9, "october": 10, "november": 11, "december": 12
}

DIGIT_WORDS = {
    "zero": "0", "oh": "0", "one": "1", "two": "2", "three": "3",
    "four": "4", "five": "5", "six": "6", "seven": "7", "eight": "8", "nine": "9"
}

NUMBER_WORDS = set(ONES.keys()) | set(TENS.keys()) | set(ORDINALS.keys()) | {
    "hundred", "thousand", "million", "billion", "point", "oh"
}

def words_to_int(text: str) -> Optional[int]:
    """Converts a phrase like 'twenty five' or 'one hundred twenty three' into an integer."""
    tokens = text.lower().replace("-", " ").split()
    total = 0
    current = 0
    valid = False
    
    for token in tokens:
        if token in ONES:
            current += ONES[token]
            valid = True
        elif token in TENS:
            current += TENS[token]
            valid = True
        elif token == "hundred":
            current = (current if current != 0 else 1) * 100
            valid = True
        elif token == "thousand":
            total += (current if current != 0 else 1) * 1000
            current = 0
            valid = True
        elif token == "million":
            total += (current if current != 0 else 1) * 1000000
            current = 0
            valid = True
        elif token in ORDINALS:
            current += ORDINALS[token]
            valid = True
        else:
            return None
    return total + current if valid else None

def get_ordinal_suffix(n: int) -> str:
    """Returns 'st', 'nd', 'rd', or 'th'."""
    if 11 <= (n % 100) <= 13:
        return "th"
    rem = n % 10
    if rem == 1:
        return "st"
    elif rem == 2:
        return "nd"
    elif rem == 3:
        return "rd"
    else:
        return "th"


class Tier1PostProcessingEngine:
    """
    Deterministic rule and regex pipeline designed to execute in <10ms.
    Guarantees thread-safe, predictable, zero-hallucination text transformation.
    """

    def __init__(self, custom_dictionary: Optional[Dict[str, str]] = None, snippets: Optional[Dict[str, str]] = None):
        # 1. Custom Dictionary (lower-case key -> Target Casing)
        self.custom_dictionary = {
            "whisper flow": "Wispr Flow",
            "wispr flow": "Wispr Flow",
            "kube ctl": "kubectl",
            "post gres": "PostgreSQL",
            "postgres": "PostgreSQL",
            "next j s": "Next.js",
            "next js": "Next.js",
            "type script": "TypeScript",
            "git hub": "GitHub",
            "supa base": "Supabase",
            "supabase": "Supabase",
            "open a i": "OpenAI",
            "openai": "OpenAI",
        }
        if custom_dictionary:
            self.custom_dictionary.update(custom_dictionary)

        # 2. Snippets and Voice Macros
        self.snippets = {
            "/cal": "https://cal.com/ravitheja/30min",
            "insert calendar link": "https://cal.com/ravitheja/30min",
            "/zoom": "https://zoom.us/j/9876543210",
            "insert zoom link": "https://zoom.us/j/9876543210",
            "insert my zoom": "https://zoom.us/j/9876543210",
        }
        if snippets:
            self.snippets.update(snippets)

        self._compile_regexes()

    def _compile_regexes(self):
        """Pre-compile all regex patterns for maximum execution speed."""

        # 1. Spoken Punctuation
        self.period_guard_words = {
            "grace", "time", "trial", "pay", "class", "menstrual", "incubation", "cooling-off", "waiting"
        }
        self.re_period = re.compile(
            r'(\b\w+\s+)?\bperiod\b(?!\s+(?:of\s+time|time|tracker|pain|piece))',
            re.IGNORECASE
        )
        self.re_full_stop = re.compile(r'\bfull\s+stop\b', re.IGNORECASE)
        self.re_comma = re.compile(r'\bcomma\b', re.IGNORECASE)
        self.re_question_mark = re.compile(r'\bquestion\s+mark\b', re.IGNORECASE)
        self.re_exclamation = re.compile(r'\bexclamation\s+(?:point|mark)\b', re.IGNORECASE)
        self.re_colon = re.compile(r'(?<!\bsemi[-\s])\bcolon\b(?!\s+(?:cancer|polyps|cleansing|surgery))', re.IGNORECASE)
        self.re_semicolon = re.compile(r'\bsemi[-\s]?colon\b', re.IGNORECASE)
        self.re_ellipsis = re.compile(r'\b(?:ellipsis|dot\s+dot\s+dot)\b', re.IGNORECASE)
        self.re_dash = re.compile(r'\b(?:em[-\s]?dash|dash|hyphen)\b', re.IGNORECASE)
        
        # Quotes and Parentheses
        self.re_open_paren = re.compile(r'\b(?:open|left)\s+paren(?:thesis)?\b', re.IGNORECASE)
        self.re_close_paren = re.compile(r'\b(?:close|right)\s+paren(?:thesis)?\b', re.IGNORECASE)
        self.re_close_quote = re.compile(r'\b(?:close\s+quote|end\s+quote|unquote)\b', re.IGNORECASE)
        self.re_open_quote = re.compile(r'\b(?:open\s+quote|quote)\b', re.IGNORECASE)

        # Lines and Paragraphs
        self.re_new_line = re.compile(r'\bnew\s*line\b', re.IGNORECASE)
        self.re_new_paragraph = re.compile(r'\bnew\s+paragraph\b', re.IGNORECASE)

        # 2. Disfluency Filtering
        self.re_fillers = re.compile(r'\b(?:um|uh|ah|erm|er|hmm)\b,?', re.IGNORECASE)
        self.re_like_uh = re.compile(r'\blike,\s*uh\b|\blike\s+uh\b', re.IGNORECASE)
        self.re_stutter = re.compile(r'\b([A-Za-z]+)\s+\1\b', re.IGNORECASE)

        # 3. Dates
        months = "|".join(MONTH_MAP.keys())
        day_pattern = (
            r'(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|'
            r'eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|'
            r'eighteenth|nineteenth|twentieth|twenty[\s-]first|twenty[\s-]second|'
            r'twenty[\s-]third|twenty[\s-]fourth|twenty[\s-]fifth|twenty[\s-]sixth|'
            r'twenty[\s-]seventh|twenty[\s-]eighth|twenty[\s-]ninth|thirtieth|thirty[\s-]first|'
            r'\d{1,2}(?:st|nd|rd|th)?)'
        )
        year_pattern = (
            r'(?:twenty\s+(?:twenty[\s-](?:one|two|three|four|five|six|seven|eight|nine)|'
            r'twenty|one|two|three|four|five|six|seven|eight|nine)|\d{4})'
        )

        self.re_date_spoken = re.compile(
            rf'\b({months})\s+({day_pattern})(?:,\s*|\s+)({year_pattern})\b|\b({months})\s+({day_pattern})\b',
            re.IGNORECASE
        )

        # Numbers for currency and percentages
        num_word_token = (
            r'(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|'
            r'thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|'
            r'thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|million|'
            r'billion|point|a|an)'
        )
        self.num_val_pattern = rf'(?:\d+(?:\.\d+)?|{num_word_token}(?:[\s-]{num_word_token})*)'

        self.re_currency = re.compile(
            rf'\b({self.num_val_pattern})\s*(dollars?|cents?|euros?|pounds?|bucks?)\b',
            re.IGNORECASE
        )

        self.re_percent = re.compile(
            rf'\b({self.num_val_pattern})\s*percent\b',
            re.IGNORECASE
        )

        self.re_time_spoken = re.compile(
            r'\b(\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\s*[:\s]\s*(\d{2}|fifteen|thirty|forty-five|forty five)?\s*(p\s*\.?\s*m\s*\.?|a\s*\.?\s*m\s*\.?|pm|am|o\'clock)\b',
            re.IGNORECASE
        )

        # Phone numbers: 7 to 11 digits
        self.re_phone_sequence = re.compile(
            r'(?:plus\s+one\s+)?(?:eight\s+hundred|\d|zero|oh|one|two|three|four|five|six|seven|eight|nine)(?:[\s-]*(?:eight\s+hundred|\d|zero|oh|one|two|three|four|five|six|seven|eight|nine)){6,11}',
            re.IGNORECASE
        )

        # 4. Spacing, Capitalization, and Cleaning
        self.re_punct_space_before = re.compile(r'\s+([.,!?:;])')
        # Space after punctuation, but NOT between digits (e.g. 10,000,000 or 4:30)
        self.re_punct_space_after = re.compile(r'((?<!\d)[,;!]|(?<!\d)[.?](?!\d)|:(?!\d))(?=[A-Za-z0-9])')
        self.re_multi_space = re.compile(r'[ \t]{2,}')
        self.re_i_capital = re.compile(r"\b(i)('m|'ve|'ll|'d|\b)", re.IGNORECASE)

    def mask_tokens(self, text: str) -> Tuple[str, Dict[str, str]]:
        """Masks URLs and protected dictionary terms with tokens to prevent punctuation corruption."""
        masks = {}
        counter = 0

        # Mask URLs
        def _mask_url(m: re.Match) -> str:
            nonlocal counter
            key = f"__TOKEN_URL_{counter}__"
            masks[key] = m.group(0)
            counter += 1
            return key

        text = re.sub(r'https?://[^\s]+', _mask_url, text)

        # Mask dotted terms like Next.js
        dotted_terms = ["Next.js", "node.js", "vue.js", "Nest.js"]
        for dt in dotted_terms:
            if dt.lower() in text.lower():
                pattern = re.compile(rf'\b{re.escape(dt)}\b', re.IGNORECASE)
                def _mask_term(m: re.Match) -> str:
                    nonlocal counter
                    key = f"__TOKEN_DICT_{counter}__"
                    masks[key] = dt
                    counter += 1
                    return key
                text = pattern.sub(_mask_term, text)

        return text, masks

    def unmask_tokens(self, text: str, masks: Dict[str, str]) -> str:
        """Restores masked tokens after formatting pipeline."""
        for key, orig in masks.items():
            text = text.replace(key, orig)
        return text

    def apply_custom_dictionary(self, text: str) -> str:
        """Applies exact phrase matching for custom vocabulary and casing."""
        for phrase, replacement in self.custom_dictionary.items():
            pattern = re.compile(rf'\b{re.escape(phrase)}\b', re.IGNORECASE)
            text = pattern.sub(replacement, text)
        return text

    def apply_snippets(self, text: str, clipboard_content: str = "") -> str:
        """Expands voice macros and interpolates dynamic variables."""
        now = datetime.datetime.now()
        for trigger, template in self.snippets.items():
            pattern = re.compile(rf'(?:^|\b){re.escape(trigger)}(?:\b|$)', re.IGNORECASE)
            if pattern.search(text):
                expanded = template.replace("{date}", now.strftime("%Y-%m-%d"))
                expanded = expanded.replace("{time}", now.strftime("%H:%M"))
                expanded = expanded.replace("{clipboard}", clipboard_content)
                text = pattern.sub(expanded, text)
        return text

    def clean_disfluencies(self, text: str) -> str:
        """Removes vocal filler sounds and repeated stutter words while preserving numbers."""
        text = self.re_like_uh.sub("like", text)
        text = self.re_fillers.sub("", text)
        
        def replace_stutter(m: re.Match) -> str:
            word = m.group(1).lower()
            if word in NUMBER_WORDS:
                return m.group(0)
            return m.group(1)

        text = self.re_stutter.sub(replace_stutter, text)
        text = self.re_stutter.sub(replace_stutter, text)
        return text

    def normalize_spoken_punctuation(self, text: str) -> str:
        """Replaces spoken punctuation keywords with actual punctuation marks."""
        text = self.re_new_paragraph.sub("\n\n", text)
        text = self.re_new_line.sub("\n", text)

        text = self.re_question_mark.sub("?", text)
        text = self.re_exclamation.sub("!", text)
        text = self.re_ellipsis.sub("...", text)
        text = self.re_semicolon.sub(";", text)
        text = self.re_colon.sub(":", text)
        text = self.re_comma.sub(",", text)
        text = self.re_full_stop.sub(".", text)
        
        def _replace_period(m: re.Match) -> str:
            prefix = m.group(1)
            if prefix:
                prev_word = prefix.strip().lower()
                if prev_word in self.period_guard_words:
                    return m.group(0)
                return prefix + "."
            return "."

        text = self.re_period.sub(_replace_period, text)
        text = self.re_dash.sub(" - ", text)

        text = self.re_open_paren.sub("(", text)
        text = self.re_close_paren.sub(")", text)
        text = self.re_close_quote.sub('"', text)
        text = self.re_open_quote.sub('"', text)

        return text

    def format_numbers_and_dates(self, text: str) -> str:
        """Transforms spelled-out numbers, dates, currencies, and percentages into standard formats."""
        
        # 1. Phone numbers FIRST before other number transformations
        def replace_phone(match: re.Match) -> str:
            raw = match.group(0).lower()
            raw = raw.replace("eight hundred", "800")
            words = raw.split()
            digits = []
            has_plus = "plus one" in raw or "+1" in raw
            for w in words:
                if w == "800":
                    digits.extend(["8", "0", "0"])
                elif w in DIGIT_WORDS:
                    digits.append(DIGIT_WORDS[w])
                elif w.isdigit():
                    digits.append(w)
            
            d_str = "".join(digits)
            if len(d_str) == 7:
                return f"{d_str[:3]}-{d_str[3:]}"
            elif len(d_str) == 10:
                return f"{d_str[:3]}-{d_str[3:6]}-{d_str[6:]}"
            elif len(d_str) == 11 and d_str[0] == "1":
                prefix = "+1 " if has_plus else "1-"
                return f"{prefix}{d_str[1:4]}-{d_str[4:7]}-{d_str[7:]}"
            return match.group(0)

        text = self.re_phone_sequence.sub(replace_phone, text)

        # 2. Dates
        def replace_date(match: re.Match) -> str:
            g = match.groups()
            if g[0]:
                month_str = g[0].capitalize()
                day_raw = g[1].strip().lower()
                year_raw = g[2]
            else:
                month_str = g[3].capitalize()
                day_raw = g[4].strip().lower()
                year_raw = None

            day_num = None
            if day_raw in ORDINALS:
                day_num = ORDINALS[day_raw]
            else:
                day_clean = day_raw.replace("-", " ")
                if day_clean in ORDINALS:
                    day_num = ORDINALS[day_clean]
                else:
                    parsed = words_to_int(day_raw)
                    if parsed and 1 <= parsed <= 31:
                        day_num = parsed
                    else:
                        digits = re.findall(r'\d+', day_raw)
                        if digits:
                            day_num = int(digits[0])

            if day_num:
                suffix = get_ordinal_suffix(day_num)
                formatted_day = f"{day_num}{suffix}" if not year_raw else str(day_num)
            else:
                formatted_day = day_raw

            if year_raw:
                year_clean = year_raw.strip().lower()
                year_num = None
                if "twenty" in year_clean:
                    parts = year_clean.split()
                    if len(parts) >= 2:
                        p1 = words_to_int(parts[0])
                        p2 = words_to_int(" ".join(parts[1:]))
                        if p1 and p2:
                            year_num = p1 * 100 + p2
                if year_num is None:
                    year_num = words_to_int(year_clean)
                if year_num is None:
                    digits = re.findall(r'\d+', year_clean)
                    year_num = int(digits[0]) if digits else year_clean
                return f"{month_str} {formatted_day}, {year_num}"
            else:
                return f"{month_str} {formatted_day}"

        text = self.re_date_spoken.sub(replace_date, text)

        # 3. Currencies
        def replace_currency(match: re.Match) -> str:
            val_raw = match.group(1).strip().lower()
            unit = match.group(2).lower()

            val = None
            if re.match(r'^\d+(\.\d+)?$', val_raw):
                val = float(val_raw) if '.' in val_raw else int(val_raw)
            else:
                val = words_to_int(val_raw)

            if val is not None:
                if "dollar" in unit or "buck" in unit:
                    return f"${val:,}" if isinstance(val, int) else f"${val:,.2f}"
                elif "cent" in unit:
                    return f"${val / 100:.2f}"
                elif "euro" in unit:
                    return f"€{val:,}" if isinstance(val, int) else f"€{val:,.2f}"
                elif "pound" in unit:
                    return f"£{val:,}" if isinstance(val, int) else f"£{val:,.2f}"
            return match.group(0)

        text = self.re_currency.sub(replace_currency, text)

        # 4. Percentages
        def replace_percent(match: re.Match) -> str:
            val_raw = match.group(1).strip().lower()
            if re.match(r'^\d+(\.\d+)?$', val_raw):
                return f"{val_raw}%"
            if "point" in val_raw:
                parts = val_raw.split("point")
                whole = words_to_int(parts[0].strip()) or 0
                dec_parts = [DIGIT_WORDS.get(w, w) for w in parts[1].strip().split()]
                return f"{whole}.{''.join(dec_parts)}%"
            val = words_to_int(val_raw)
            if val is not None:
                return f"{val}%"
            return match.group(0)

        text = self.re_percent.sub(replace_percent, text)

        # 5. Times
        def replace_time(match: re.Match) -> str:
            hour_raw = match.group(1).lower()
            min_raw = match.group(2)
            ampm_raw = match.group(3).lower().replace(".", "").replace(" ", "")

            hour = ONES.get(hour_raw) if hour_raw in ONES else (int(hour_raw) if hour_raw.isdigit() else None)
            if hour is None:
                return match.group(0)

            minute = "00"
            if min_raw:
                min_clean = min_raw.strip().lower()
                if min_clean in ("thirty", "30"):
                    minute = "30"
                elif min_clean in ("fifteen", "15"):
                    minute = "15"
                elif min_clean in ("forty-five", "forty five", "45"):
                    minute = "45"
                elif min_clean.isdigit():
                    minute = f"{int(min_clean):02d}"
                else:
                    m_val = words_to_int(min_clean)
                    if m_val is not None:
                        minute = f"{m_val:02d}"

            if ampm_raw in ("pm", "p"):
                ampm = "PM"
            elif ampm_raw in ("am", "a"):
                ampm = "AM"
            elif "clock" in ampm_raw:
                ampm = ""
            else:
                ampm = ampm_raw.upper()

            return f"{hour}:{minute} {ampm}".strip()

        text = self.re_time_spoken.sub(replace_time, text)

        return text

    def normalize_spacing_and_capitalization(self, text: str) -> str:
        """Handles spacing around punctuation, cleans up repeated whitespace, and capitalizes sentences."""
        if not text:
            return ""

        text = self.re_punct_space_before.sub(r'\1', text)
        text = self.re_punct_space_after.sub(r'\1 ', text)

        text = re.sub(r'([,;:])\s*[,;:]+', r'\1', text)
        text = re.sub(r'\s*,\s*\.', '.', text)

        text = re.sub(r'\(\s+', '(', text)
        text = re.sub(r'\s+\)', ')', text)
        text = re.sub(r'"\s+([^"]+?)\s+"', r'"\1"', text)
        # Typographical convention: punctuation inside quotes (". " -> ".)
        text = re.sub(r'"([.,!?;])', r'\1"', text)

        def cap_i(match: re.Match) -> str:
            suffix = match.group(2)
            return "I" + suffix

        text = self.re_i_capital.sub(cap_i, text)

        lines = text.split("\n")
        capitalized_lines = []
        for line in lines:
            line = line.strip()
            if not line:
                capitalized_lines.append("")
                continue
            
            # Capitalize first char
            line = line[0].upper() + line[1:] if len(line) > 1 else line.upper()

            # Capitalize inside quotes if starting with quote
            if line.startswith('"') and len(line) > 1:
                line = '"' + line[1].upper() + line[2:]

            def cap_after_punct(m: re.Match) -> str:
                return m.group(1) + m.group(2).upper()

            line = re.sub(r'([.!?]\s+)([a-z])', cap_after_punct, line)
            capitalized_lines.append(line)

        text = "\n".join(capitalized_lines)
        text = self.re_multi_space.sub(" ", text).strip()

        return text

    def process(self, raw_transcript: str, clipboard_content: str = "") -> Tuple[str, float]:
        """
        Executes the full Tier 1 pipeline.
        Returns: (transformed_text, execution_time_ms)
        """
        start_time = time.perf_counter()

        text = raw_transcript

        # Step 1: Pre-dictionary & Snippet expansion
        text = self.apply_snippets(text, clipboard_content)
        text = self.apply_custom_dictionary(text)

        # Step 2: Mask URLs and delicate tokens
        text, masks = self.mask_tokens(text)

        # Step 3: Spoken Punctuation Normalization
        text = self.normalize_spoken_punctuation(text)

        # Step 4: Spacing cleanup before number matching
        text = self.re_punct_space_before.sub(r'\1', text)

        # Step 5: Numerical & Temporal Formatting
        text = self.format_numbers_and_dates(text)

        # Step 6: Disfluency & Stutter Filtering
        text = self.clean_disfluencies(text)

        # Step 7: Post-casing, Punctuation Spacing, and Sentence Capitalization
        text = self.normalize_spacing_and_capitalization(text)

        # Step 8: Unmask tokens and restore exact dictionary casing
        text = self.unmask_tokens(text, masks)
        text = self.apply_custom_dictionary(text)

        elapsed_ms = (time.perf_counter() - start_time) * 1000.0
        return text, elapsed_ms
