use std::time::{Duration, Instant};

use taskforest_core::{DiagnosticBundleErrorKind, DiagnosticBundlePlan, DiagnosticSource};
use taskmanager_application::{DiagnosticBundleSession, DiagnosticBundleTarget};

use super::*;
use taskmanager_application::DiagnosticBundleCompletion;

#[test]
fn chart_svg_publishes_exact_bytes_only_to_an_explicit_svg_target() {
    let dir = test_directory("chart-svg");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("chart.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><title>CPU</title></svg>"#;
    save_chart_svg(&file, svg).unwrap();
    assert!(save_chart_svg(&file, "partial").is_err());
    assert!(save_chart_svg(&file.with_extension("txt"), svg).is_err());
    assert!(save_chart_svg(Path::new("relative.svg"), svg).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), svg);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_file(file).unwrap();
    fs::remove_dir(dir).unwrap();
}

fn plan(contents: &str) -> DiagnosticBundlePlan {
    DiagnosticBundlePlan::prepare(
        vec![DiagnosticSource {
            name: "facts.txt".into(),
            contents: contents.into(),
        }],
        [],
    )
    .expect("plan")
}

fn test_directory(label: &str) -> PathBuf {
    crate::test_support::repo_temp_dir().join(format!("taskforest-diagnostic-{label}"))
}

fn wait_for_completion(
    session: &mut DiagnosticBundleSession<DiagnosticBundleClient>,
) -> DiagnosticBundleCompletion {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(completion) = session.drain().into_iter().next() {
            return completion;
        }
        assert!(Instant::now() < deadline, "completion timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn app_host_worker_publishes_sanitized_bundle_transactionally() {
    let directory = test_directory("write");
    std::fs::create_dir(&directory).expect("directory");
    let destination = directory.join("bundle.json");
    let coordinator = DiagnosticBundleCoordinator::start().expect("worker");
    let mut session = DiagnosticBundleSession::new(coordinator.client());
    session
        .submit(
            plan("safe facts"),
            DiagnosticBundleTarget::path(&destination),
        )
        .expect("submit");
    let completion = wait_for_completion(&mut session);
    assert_eq!(completion.destination, destination);
    completion.result.expect("write");
    assert!(
        std::fs::read_to_string(&destination)
            .expect("bundle")
            .contains("safe facts")
    );
    drop(session);
    drop(coordinator);
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn filesystem_failure_remains_typed() {
    let directory = test_directory("missing-parent");
    let destination = directory.join("bundle.json");
    let coordinator = DiagnosticBundleCoordinator::start().expect("worker");
    let mut session = DiagnosticBundleSession::new(coordinator.client());
    session
        .submit(plan("safe"), DiagnosticBundleTarget::path(&destination))
        .expect("admission");
    let error = wait_for_completion(&mut session)
        .result
        .expect_err("missing parent");
    assert_eq!(error.kind(), DiagnosticBundleErrorKind::Io);
}

#[test]
fn invalid_current_directory_target_is_rejected_before_resolution() {
    let error = resolve_target(&DiagnosticBundleTarget::current_directory("../escape.json"))
        .expect_err("path traversal must not reach current_dir().join()");
    assert_eq!(error.kind(), DiagnosticBundleErrorKind::InvalidTarget);
}

#[test]
fn executor_panic_resolves_the_request_and_types_the_dead_lane() {
    let coordinator = DiagnosticBundleCoordinator::start_with_executor(Arc::new(|_request| {
        panic!("fixture bundle fault");
    }))
    .expect("worker");
    let mut session = DiagnosticBundleSession::new(coordinator.client());
    session
        .submit(
            plan("safe"),
            DiagnosticBundleTarget::current_directory("fault.json"),
        )
        .expect("admission");
    let completion = wait_for_completion(&mut session);
    let error = completion.result.expect_err("faulted bundle must fail");
    assert_eq!(error.kind(), DiagnosticBundleErrorKind::Unavailable);
    assert!(
        error
            .detail()
            .is_some_and(|detail| detail.contains("fixture bundle fault"))
    );

    // Probe on an independent session: `close()` resets its one-active-request
    // state, so a request admitted during the brief window between the
    // terminal completion and the exit-flag publication cannot wedge the
    // probe at Busy before the typed stop becomes visible.
    let mut probe = DiagnosticBundleSession::new(coordinator.client());
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match probe.submit(
            plan("probe"),
            DiagnosticBundleTarget::current_directory("probe.json"),
        ) {
            Err(error) if error.kind() == DiagnosticBundleErrorKind::Unavailable => break,
            outcome => {
                assert!(
                    Instant::now() < deadline,
                    "lane never reported its typed stop (last outcome: {outcome:?})"
                );
                probe.close();
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    assert!(probe.drain().is_empty());
    drop(probe);
    drop(session);
    drop(coordinator);
}
