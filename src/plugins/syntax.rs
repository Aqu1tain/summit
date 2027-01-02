//! Lönn plugins may use a few constructs that plain Lua lacks.

/// Rewrites compound assignments, ternaries, lambdas and arrow loops into plain Lua.
pub fn to_plain_lua(source: &str) -> String {
    source.lines().map(|line| rewrite_line(line) + "\n").collect()
}

fn rewrite_line(line: &str) -> String {
    let code_end = comment_start(line).unwrap_or(line.len());
    let (code, comment) = line.split_at(code_end);
    let code = rewrite_arrow_loop(code);
    let code = rewrite_lambda(&code);
    let code = rewrite_ternary(&code);
    rewrite_assignment(&rewrite_string_keys(&code)) + comment
}

/// `{ "key" = value }` becomes `{ ["key"] = value }`.
fn rewrite_string_keys(code: &str) -> String {
    let mut signs = code_positions(code).filter(|(_, c)| *c == '=').map(|(i, _)| i);
    let Some(equals) = signs.find(|&i| {
        code[..i].trim_end().ends_with('"') && !code[i + 1..].starts_with('=')
    }) else {
        return code.to_string();
    };
    let key_end = code[..equals].trim_end().len();
    let Some(key_start) = code[..key_end - 1].rfind('"') else { return code.to_string() };
    if !code[..key_start].trim_end().chars().last().is_none_or(|c| c == '{' || c == ',') {
        return code.to_string();
    }
    format!(
        "{}[{}] ={}",
        &code[..key_start],
        &code[key_start..key_end],
        rewrite_string_keys(&code[equals + 1..]),
    )
}

/// Byte positions outside of string literals.
fn code_positions(line: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut quote = None;
    let mut escaped = false;
    line.char_indices().filter(move |&(_, c)| {
        if let Some(q) = quote {
            let closes = c == q && !escaped;
            escaped = c == '\\' && !escaped;
            if closes {
                quote = None;
            }
            return false;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            return false;
        }
        true
    })
}

fn comment_start(line: &str) -> Option<usize> {
    code_positions(line).map(|(i, _)| i).find(|&i| line[i..].starts_with("--"))
}

fn rewrite_arrow_loop(code: &str) -> String {
    let arrow = code_positions(code).map(|(i, _)| i).find(|&i| code[i..].starts_with(" <- "));
    let Some(arrow) = arrow.filter(|_| code.trim_start().starts_with("for ")) else {
        return code.to_string();
    };
    let (names, rest) = (&code[..arrow], &code[arrow + 4..]);
    match rest.rfind(" do") {
        Some(end) => format!("{names} in __iter({}){}", &rest[..end], &rest[end..]),
        None => code.to_string(),
    }
}

fn rewrite_lambda(code: &str) -> String {
    let positions: Vec<(usize, char)> = code_positions(code).collect();
    let arrow = positions.iter().position(|&(i, _)| code[i..].starts_with("->"));
    let Some(arrow) = arrow else { return code.to_string() };
    let Some(open) = unmatched(positions[..arrow].iter().rev(), ')', '(') else {
        return code.to_string();
    };
    let Some(close) = unmatched(positions[arrow..].iter(), '(', ')') else {
        return code.to_string();
    };
    let arrow = positions[arrow].0;
    rewrite_lambda(&format!(
        "{}(function({}) return{} end){}",
        &code[..open],
        code[open + 1..arrow].trim(),
        &code[arrow + 2..close],
        &code[close + 1..],
    ))
}

fn rewrite_ternary(code: &str) -> String {
    let positions: Vec<(usize, char)> = code_positions(code).collect();
    let Some(question) = positions.iter().position(|&(_, c)| c == '?') else {
        return code.to_string();
    };
    let Some(open) = unmatched(positions[..question].iter().rev(), ')', '(') else {
        return code.to_string();
    };
    let Some(close) = unmatched(positions[question..].iter(), '(', ')') else {
        return code.to_string();
    };
    let question = positions[question].0;
    let Some(colon) = top_level_colon(&positions, question, close) else {
        return code.to_string();
    };
    let replaced = format!(
        "{}(function() if {} then return {} else return {} end end)(){}",
        &code[..open],
        &code[open + 1..question],
        &code[question + 1..colon],
        &code[colon + 1..close],
        &code[close + 1..],
    );
    rewrite_ternary(&replaced)
}

fn unmatched<'a>(
    positions: impl Iterator<Item = &'a (usize, char)>,
    opening: char,
    closing: char,
) -> Option<usize> {
    let mut depth = 0;
    for &(i, c) in positions {
        if c == opening {
            depth += 1;
        } else if c == closing {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

fn top_level_colon(positions: &[(usize, char)], from: usize, to: usize) -> Option<usize> {
    let mut depth = 0;
    positions.iter().filter(|(i, _)| *i > from && *i < to).find_map(|&(i, c)| {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        (c == ':' && depth == 0).then_some(i)
    })
}

fn rewrite_assignment(code: &str) -> String {
    const OPERATORS: [&str; 7] = ["..=", "+=", "-=", "*=", "/=", "%=", ":="];
    let found = code_positions(code)
        .find_map(|(i, _)| Some((i, *OPERATORS.iter().find(|op| code[i..].starts_with(**op))?)));
    let Some((at, operator)) = found else { return code.to_string() };

    let target_end = code[..at].trim_end().len();
    let target_start = target_start(&code[..target_end]);
    let target = &code[target_start..target_end];
    let value = &code[at + operator.len()..];
    if *operator == *":=" {
        return format!("{}{target} = {target}:{}", &code[..target_start], value.trim_start());
    }
    let value_end = value
        .rfind(" end")
        .filter(|&end| value[end + 4..].trim().is_empty() && !value.contains("function"))
        .unwrap_or(value.trim_end().len());
    format!(
        "{}{target} = {target} {} ({}){}",
        &code[..target_start],
        operator.trim_end_matches('='),
        value[..value_end].trim(),
        &value[value_end..],
    )
}

fn target_start(code: &str) -> usize {
    let mut depth = 0;
    for (i, c) in code.char_indices().rev() {
        match c {
            ']' | ')' => depth += 1,
            '[' | '(' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_alphanumeric() || "_.:".contains(c) => {}
            _ => return i + c.len_utf8(),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewritten(line: &str) -> String {
        to_plain_lua(line).trim_end().to_string()
    }

    #[test]
    fn compound_assignments_are_expanded() {
        assert_eq!(rewritten("x += 1 -- up"), "x = x + (1) -- up");
        assert_eq!(rewritten("  p[key] -= step / 2"), "  p[key] = p[key] - (step / 2)");
        assert_eq!(rewritten("if a then s.x -= 6 end"), "if a then s.x = s.x - (6) end");
        assert_eq!(rewritten("path ..= \"_h\""), "path = path .. (\"_h\")");
        assert_eq!(rewritten("  r := gsub(\"_\", \" \")"), "  r = r:gsub(\"_\", \" \")");
        assert_eq!(rewritten("a += (b and 8 or -8)"), "a = a + ((b and 8 or -8))");
    }

    #[test]
    fn strings_are_left_alone() {
        assert_eq!(rewritten("  Lönn = \"é\""), "  Lönn = \"é\"");
        assert_eq!(rewritten("print(\"a += b ? c : d\")"), "print(\"a += b ? c : d\")");
    }

    #[test]
    fn ternaries_become_functions() {
        assert_eq!(
            rewritten("return \"x/\"..(e.s == \"y\" ? \"a/b\" : e.s)..\"/\""),
            "return \"x/\"..(function() if e.s == \"y\"  then return  \"a/b\"  else return  e.s end end)()..\"/\"",
        );
    }

    #[test]
    fn string_keys_get_brackets() {
        assert_eq!(rewritten("d = {\"a\" = 1, \"b\" = 2}"), "d = {[\"a\"] = 1, [\"b\"] = 2}");
        assert_eq!(rewritten("if k == \"a\" == b then"), "if k == \"a\" == b then");
    }

    #[test]
    fn lambdas_become_functions() {
        let expected = "local f = s and (function(a, b) return a == b end) or g";
        assert_eq!(rewritten("local f = s and (a, b -> a == b) or g"), expected);
        assert_eq!(rewritten("f((-> g()))"), "f((function() return g() end))");
    }

    #[test]
    fn arrow_loops_use_an_iterator() {
        assert_eq!(rewritten("for k, v <- t do"), "for k, v in __iter(t) do");
    }
}
