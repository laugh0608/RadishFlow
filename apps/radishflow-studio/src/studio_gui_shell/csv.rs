pub(super) fn csv_cell(value: &str, text_cell: bool) -> String {
    // Quoting alone does not prevent spreadsheet formula interpretation. Escape
    // leading apostrophes too, making this text-only prefix reversible.
    let prefix = text_cell
        && (value.starts_with('\'')
            || value
                .trim_start_matches([' ', '\t', '\r', '\n', '\u{feff}'])
                .starts_with(['=', '+', '-', '@'])
            || value.starts_with(['\t', '\r', '\n']));
    format!(
        "\"{}{}\"",
        if prefix { "'" } else { "" },
        value.replace('"', "\"\"")
    )
}
