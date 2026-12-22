pub fn table(markdown: &str, heading: &str, columns: &[&str]) -> Result<Vec<Vec<String>>, String> {
    let lines: Vec<&str> = markdown.lines().map(str::trim).collect();
    let mut places = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| **line == heading);
    let (Some((place, _)), None) = (places.next(), places.next()) else {
        return Err(format!("there must be one heading \"{heading}\""));
    };
    let mut rows = lines
        .iter()
        .skip(place + 1)
        .take_while(|line| !line.starts_with('#'))
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .map(|line| cells(line));
    if rows.next().is_none_or(|row| row != columns) {
        let expected = columns.join(" | ");
        return Err(format!(
            "the table under \"{heading}\" must have the columns {expected}"
        ));
    }
    let ruler = rows.next().unwrap_or_default();
    if ruler.len() != columns.len() || !ruler.iter().all(|cell| cell.starts_with("---")) {
        return Err(format!("the table under \"{heading}\" has no ruler line"));
    }
    let rows: Vec<Vec<String>> = rows.collect();
    match rows.iter().find(|row| row.len() != columns.len()) {
        Some(row) => {
            let shown = row.join(" | ");
            Err(format!(
                "a row under \"{heading}\" has the wrong width: {shown}"
            ))
        }
        None => Ok(rows),
    }
}

fn cells(line: &str) -> Vec<String> {
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = vec![String::new()];
    let mut escaped = false;
    for letter in inner.chars() {
        if letter == '|' && !escaped {
            cells.push(String::new());
            continue;
        }
        escaped = letter == '\\' && !escaped;
        if let Some(cell) = cells.last_mut() {
            cell.push(letter);
        }
    }
    cells
        .iter()
        .map(|cell| cell.trim().trim_matches('`').replace("\\|", "|"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_table_under_its_heading() {
        let text = "## A\n\ntext\n\n| B | C |\n|---|---|\n| `x` | a \\| b |\n\n## D\n| B | C |\n";
        let rows = table(text, "## A", &["B", "C"]);
        assert_eq!(rows, Ok(vec![vec!["x".to_owned(), "a | b".to_owned()]]));
        assert!(table(text, "## D", &["B", "C"]).is_err());
        assert!(table(text, "## E", &["B", "C"]).is_err());
        assert!(table(text, "## A", &["B"]).is_err());
        assert!(table("## A\n| B |\n|---|\n| x | y |\n", "## A", &["B"]).is_err());
    }
}
