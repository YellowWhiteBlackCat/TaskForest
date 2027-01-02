use super::*;

fn stat_line(pid: u32, comm: &str, start_token: u64) -> String {
    // /proc/<pid>/stat: pid (comm) state ppid ... starttime is field 22.
    // After `)` the fields start at field 3 (state); field 22 is index 19.
    let fields: Vec<String> = (0..20)
        .map(|index| {
            if index == 19 {
                start_token.to_string()
            } else {
                "0".to_owned()
            }
        })
        .collect();
    format!("{pid} ({comm}) {}", fields.join(" "))
}

#[test]
fn start_token_parses_field_22_even_with_spaces_and_parens_in_comm() {
    let text = stat_line(4242, "worker (pool) name", 987_654);
    assert_eq!(parse_proc_stat_start_token(&text), Some(987_654));
}

#[test]
fn start_token_rejects_malformed_stat_text() {
    assert_eq!(parse_proc_stat_start_token("malformed"), None);
    assert_eq!(parse_proc_stat_start_token("1 (x) S 2 3"), None);
    let mut malformed = vec!["0"; 19];
    malformed.push("not-a-number");
    let text = format!("1 (x) {}", malformed.join(" "));
    assert_eq!(parse_proc_stat_start_token(&text), None);
}

#[test]
fn socket_inode_target_requires_exact_socket_bracket_form() {
    assert_eq!(parse_socket_inode_target("socket:[123]"), Some(123));
    assert_eq!(parse_socket_inode_target("pipe:[123]"), None);
    assert_eq!(parse_socket_inode_target("socket:[bad]"), None);
    assert_eq!(parse_socket_inode_target("socket:[123"), None);
    assert_eq!(parse_socket_inode_target("/tmp/socket:[123]"), None);
}
