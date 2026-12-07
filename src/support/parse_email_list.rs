use laravel::validation::invalid;

pub fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.is_empty() || trimmed.len() > 254 || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return false;
    }
    true
}

pub fn parse_email_list(input: &str) -> laravel::Result<Vec<String>> {
    let mut rows = Vec::new();
    let mut current_row_num = 0usize;
    let mut has_header = false;

    for raw_line in input.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }

        let Some(cell) = parse_single_column_csv_row(line) else {
            invalid!(email_list => "There must be one column for all rows");
        };

        let value = cell.trim();
        if value.is_empty() {
            continue;
        }

        current_row_num += 1;
        if current_row_num == 1 && value == "email" {
            has_header = true;
            continue;
        }

        if !is_valid_email(value) {
            invalid!(email_list => format!("Rows {current_row_num} does not contain an email"));
        }

        rows.push(value.to_string());
    }

    if rows.is_empty() {
        let msg = if has_header {
            "no emails given"
        } else {
            "No list content"
        };
        invalid!(email_list => msg);
    }

    Ok(rows)
}

pub fn normalize_unique_emails(emails: &[String]) -> laravel::Result<Vec<String>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in emails {
        let email = raw.trim().to_lowercase();
        if email.is_empty() {
            continue;
        }
        if !is_valid_email(&email) {
            invalid!(emails => format!("Invalid email: {email}"));
        }
        if seen.insert(email.clone()) {
            out.push(email);
        }
    }
    if out.is_empty() {
        invalid!(emails => "Provide at least one email.");
    }
    Ok(out)
}

fn parse_single_column_csv_row(line: &str) -> Option<String> {
    if line.starts_with('"') {
        let mut chars = line.char_indices().skip(1);
        let mut value = String::new();
        while let Some((idx, ch)) = chars.next() {
            if ch == '"' {
                if let Some((_, '"')) = chars.clone().next() {
                    chars.next();
                    value.push('"');
                } else {
                    let rest = &line[idx + 1..];
                    return rest.trim().is_empty().then_some(value);
                }
            } else {
                value.push(ch);
            }
        }
        None
    } else if line.contains(',') {
        None
    } else {
        Some(line.to_string())
    }
}
