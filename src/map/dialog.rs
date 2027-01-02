//! Texts of a mod, in the `Dialog/English.txt` the game reads.

/// Takes the face of who spoke last out of the box.
const NOBODY: &str = "{portrait none}";

/// What one character says before the player presses a button.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub speaker: Option<Speaker>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Speaker {
    pub name: String,
    pub right: bool,
    pub expression: String,
    /// Words this does not know about, kept as they are.
    other: Vec<String>,
}

impl Speaker {
    pub fn new(name: &str, right: bool, expression: &str) -> Self {
        Self { name: name.into(), right, expression: expression.into(), other: Vec::new() }
    }

    /// Reads `MADELINE left normal`.
    fn parse(tag: &str) -> Option<Self> {
        let mut words = tag.split_whitespace();
        let mut speaker = Self::new(&words.next()?.to_lowercase(), false, "");
        for word in words {
            match word.to_lowercase().as_str() {
                "left" => speaker.right = false,
                "right" => speaker.right = true,
                expression if speaker.expression.is_empty() => speaker.expression = expression.to_string(),
                _ => speaker.other.push(word.to_string()),
            }
        }
        Some(speaker)
    }

    fn tag(&self) -> String {
        let side = if self.right { "right" } else { "left" };
        let words = [self.name.to_uppercase(), side.to_string(), self.expression.clone()];
        let words = words.into_iter().chain(self.other.iter().cloned()).filter(|word| !word.is_empty());
        format!("[{}]", words.collect::<Vec<_>>().join(" "))
    }
}

/// The lines of a text, or nothing when the file does not have it.
pub fn read(file: &str, key: &str) -> Option<Vec<Line>> {
    let lines: Vec<&str> = file.lines().collect();
    let (start, end) = span(&lines, key)?;
    let first = lines[start].split_once('=').map_or("", |(_, text)| text);
    let mut speaker = None;
    let mut read = Vec::new();
    for line in std::iter::once(first).chain(lines[start + 1..end].iter().copied()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == NOBODY {
            speaker = None;
            continue;
        }
        if let Some(tag) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            speaker = Speaker::parse(tag);
            continue;
        }
        read.push(Line { speaker: speaker.clone(), text: line.replace("{n}", "\n") });
    }
    Some(read)
}

/// The file with a text changed, added or taken out when there is nothing left of it.
pub fn write(file: &str, key: &str, lines: &[Line]) -> String {
    let all: Vec<&str> = file.lines().collect();
    let (start, end) = span(&all, key).unwrap_or((all.len(), all.len()));
    let mut kept: Vec<String> = all[..start].iter().map(|line| line.to_string()).collect();
    let written = lines.iter().filter(|line| !line.text.trim().is_empty());
    let mut speaker = &None;
    let mut entry = Vec::new();
    for line in written {
        // Saying again who speaks would close the box and open it again.
        if line.speaker != *speaker {
            let tag = line.speaker.as_ref().map_or(NOBODY.to_string(), Speaker::tag);
            entry.push(format!("    {tag}"));
            speaker = &line.speaker;
        }
        let text = line.text.trim().lines().map(str::trim).collect::<Vec<_>>().join("{n}");
        entry.push(format!("    {text}"));
    }
    if !entry.is_empty() {
        if start == all.len() && kept.last().is_some_and(|line| !line.trim().is_empty()) {
            kept.push(String::new());
        }
        kept.push(format!("{key}="));
        kept.extend(entry);
        if end < all.len() {
            kept.push(String::new());
        }
    }
    kept.extend(all[end..].iter().map(|line| line.to_string()));
    kept.join("\n") + "\n"
}

/// A text of one line, such as the name of a chapter.
pub fn read_name(file: &str, key: &str) -> Option<String> {
    read(file, key)?.into_iter().next().map(|line| line.text)
}

/// The file with a name changed, added or taken out when it is empty.
pub fn write_name(file: &str, key: &str, name: &str) -> String {
    let all: Vec<&str> = file.lines().collect();
    let (start, end) = span(&all, key).unwrap_or((all.len(), all.len()));
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let entry = (!name.is_empty()).then(|| format!("{key}= {name}"));
    // Empty lines below it belong to what comes next.
    let blank = all[start..end].iter().rev().take_while(|line| line.trim().is_empty()).count();
    let kept = all[..start].iter().map(|line| line.to_string()).chain(entry);
    let kept: Vec<String> = kept.chain(all[end - blank..].iter().map(|line| line.to_string())).collect();
    kept.join("\n") + "\n"
}

/// What the game looks a name up by.
pub fn key(path: &str) -> String {
    path.replace(['/', '-', '+', ' '], "_")
}

/// Lines from the name of a text to the next one.
fn span(lines: &[&str], key: &str) -> Option<(usize, usize)> {
    let start = lines.iter().position(|line| key_of(line).is_some_and(|k| k.eq_ignore_ascii_case(key)))?;
    let rest = lines[start + 1..].iter();
    let next = rest.take_while(|line| key_of(line).is_none() && !line.trim_start().starts_with('#'));
    Some((start, start + 1 + next.count()))
}

fn key_of(line: &str) -> Option<&str> {
    let (key, _) = line.trim_start_matches('\u{feff}').split_once('=')?;
    let key = key.trim();
    let is_name = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    is_name.then_some(key)
}

/// A name no text has yet, out of where it is used.
pub fn new_key(file: &str, map: &str, room: &str) -> String {
    let plain = |text: &str| -> String {
        text.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
    };
    let lines: Vec<&str> = file.lines().collect();
    let base = format!("{}_{}", plain(map), plain(room));
    let names = (1..).map(|number| format!("{base}_{number}"));
    names.into_iter().find(|name| span(&lines, name).is_none()).unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\u{feff}# Names\nmod_title= My map\n\nTALK=\n    {anchor top}\n    [MADELINE left normal]\n    Excuse me?{n}Hello?\n    Anyone?\n\n    [GRANNY right laugh pop]\n    Ha.\n\n# Later\nEND= Bye\n";

    fn line(speaker: Option<(&str, bool, &str)>, text: &str) -> Line {
        let speaker = speaker.map(|(name, right, expression)| Speaker::new(name, right, expression));
        Line { speaker, text: text.into() }
    }

    #[test]
    fn texts_are_read_with_who_speaks() {
        let lines = read(FILE, "talk").unwrap();
        let madeline = Some(("madeline", false, "normal"));
        assert_eq!(lines[0], line(None, "{anchor top}"));
        assert_eq!(lines[1], line(madeline, "Excuse me?\nHello?"));
        assert_eq!(lines[2], line(madeline, "Anyone?"));
        assert_eq!(lines[3].speaker.as_ref().unwrap().other, ["pop"]);
        assert_eq!(read(FILE, "END").unwrap(), [line(None, "Bye")]);
        assert_eq!(read(FILE, "NOTHING"), None);
    }

    #[test]
    fn a_change_leaves_the_rest_of_the_file_alone() {
        let mut lines = read(FILE, "TALK").unwrap();
        let same = write(FILE, "TALK", &lines);
        assert_eq!(read(&same, "TALK").unwrap(), lines);
        lines[3].text = "No.".into();
        let changed = write(FILE, "TALK", &lines);
        assert!(changed.starts_with("\u{feff}# Names\nmod_title= My map\n\nTALK=\n"));
        assert!(changed.ends_with("    [GRANNY right laugh pop]\n    No.\n\n# Later\nEND= Bye\n"));
        assert_eq!(changed.matches("[MADELINE").count(), 1);
    }

    #[test]
    fn texts_are_added_and_taken_out() {
        let added = write(FILE, "NEW", &[line(Some(("theo", true, "")), "Yo")]);
        assert!(added.ends_with("END= Bye\n\nNEW=\n    [THEO right]\n    Yo\n"));
        assert_eq!(write(&added, "NEW", &[line(None, " ")]).trim_end(), FILE.trim_end());
        assert_eq!(write("", "A", &[line(None, "b")]), "A=\n    b\n");
    }

    #[test]
    fn nobody_can_speak_after_someone() {
        let lines = [line(Some(("theo", true, "normal")), "Yo"), line(None, "The wind blows.")];
        let file = write("", "A", &lines);
        assert_eq!(file, "A=\n    [THEO right normal]\n    Yo\n    {portrait none}\n    The wind blows.\n");
        assert_eq!(read(&file, "A").unwrap(), lines);
    }

    #[test]
    fn names_take_one_line() {
        let changed = write_name(FILE, "mod_title", "  The  night ");
        assert!(changed.starts_with("\u{feff}# Names\nmod_title= The night\n\nTALK=\n"));
        assert_eq!(read_name(&changed, "MOD_TITLE").as_deref(), Some("The night"));
        assert_eq!(write_name(&write_name(FILE, "new", "a"), "new", ""), FILE);
        assert_eq!(write_name("", "a", "b"), "a= b\n");
        assert_eq!(read_name(FILE, "nothing"), None);
    }

    #[test]
    fn new_names_are_free() {
        assert_eq!(new_key("", "1-Night Climb", "a-00"), "1_NIGHT_CLIMB_A_00_1");
        assert_eq!(new_key("1_x_A_1= y", "1-x", "a"), "1_X_A_2");
    }
}
