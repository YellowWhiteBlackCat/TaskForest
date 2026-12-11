use super::*;

#[test]
fn sysvipc_shm_table_parses_segments_with_kernel_pid_honesty() {
    let text = "key shmid perms size cpid lpid nattch\n\
         305419896 327681 600 4194304 4242 0 2\n\
         0 327682 644 1048576 0 7777 0\n\
         malformed row\n";
    let segments = parse_sysv_shm_table(text);
    assert_eq!(segments.len(), 2, "malformed rows never fabricate segments");
    assert_eq!(segments[0].id, 327_681);
    assert_eq!(segments[0].creator_pid, Some(4242));
    assert_eq!(segments[0].last_pid, None, "kernel pid 0 records no pid");
    assert_eq!(segments[0].attached_count, 2);
    assert_eq!(segments[1].creator_pid, None);
    assert_eq!(segments[1].last_pid, Some(7777));
}
