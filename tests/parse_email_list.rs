use app::support::parse_email_list;

#[laravel::test]
fn returns_emails_from_a_single_column_with_an_optional_header() -> laravel::Result<()> {
    let emails = parse_email_list("email\none@southern.edu\ntwo@southern.edu\n")?;
    assert_eq!(emails, vec!["one@southern.edu", "two@southern.edu"]);
    Ok(())
}

#[laravel::test]
fn keeps_list_with_just_emails() -> laravel::Result<()> {
    let emails = parse_email_list("one@southern.edu\ntwo@southern.edu")?;
    assert_eq!(emails, vec!["one@southern.edu", "two@southern.edu"]);
    Ok(())
}

#[laravel::test]
fn rejects_lists_with_rows_that_have_more_than_one_column() {
    let result = parse_email_list("one@southern.edu,extra\n");
    assert!(result.is_err());
}

#[laravel::test]
fn rejects_list_with_just_email_header() {
    let result = parse_email_list("email");
    assert!(result.is_err());
}
