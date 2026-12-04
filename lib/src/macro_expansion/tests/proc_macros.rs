use super::*;

#[test]
fn function_like_proc_macro_expands_top_level_invocation() {
    let config = test_config();
    let generated_tokens = vec![
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Ident("main".to_string())),
        Token::from(TokenType::Equal),
        Token::from(TokenType::Arrow),
        Token::from(TokenType::Number("0".to_string())),
        Token::from(TokenType::Eol),
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Eol),
        Token::from(TokenType::Eof),
    ];
    let response = proc_macro::ProcMacroResponse::Expand {
        output: proc_macro::encode_tokens(&generated_tokens).unwrap(),
    };
    let (artifact, temp_dir) = proc_macro_artifact_with_response("make_main", response);
    let input_program = parse_string("%make_main", &config).unwrap();
    let context = MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact);

    let expanded = expand_macros_with_context(input_program, &context).unwrap();

    assert!(!expanded.module.has_macro_invoc());
    assert!(expanded.module.top_level_from_ident("main").is_some());

    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn proc_macro_diagnostics_use_invocation_span() {
    let config = test_config();
    let (artifact, temp_dir) = proc_macro_artifact_with_response(
        "fail_macro",
        proc_macro::ProcMacroResponse::Diagnostics {
            messages: vec!["boom".to_string()],
        },
    );
    let input_program = parse_string("%fail_macro", &config).unwrap();
    let context = MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact);

    let diagnostics = expand_macros_with_context(input_program, &context)
        .expect_err("proc macro diagnostics should fail expansion");

    let diagnostic = diagnostics.0.first().expect("expected diagnostic");
    assert!(diagnostic.message.contains("fail_macro"));
    assert_eq!(
        diagnostic.code,
        Some(crate::diagnostic::DiagnosticCode::Macro)
    );
    let crate::diagnostic::DiagnosticLocation::Source(span) = &diagnostic.location else {
        panic!("macro diagnostic should have a source location");
    };
    assert!(span.end > span.start);

    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn proc_macro_diagnostics_include_expansion_trace_label() {
    let config = test_config();
    let (artifact, temp_dir) = proc_macro_artifact_with_response(
        "fail_macro",
        proc_macro::ProcMacroResponse::Diagnostics {
            messages: vec!["boom".to_string()],
        },
    );
    let input_program = parse_string("%fail_macro", &config).unwrap();
    let context = MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact);

    let diagnostics = expand_macros_with_context(input_program, &context)
        .expect_err("proc macro diagnostics should fail expansion");

    let diagnostic = diagnostics.0.first().expect("expected diagnostic");
    assert!(diagnostic
        .primary
        .iter()
        .chain(diagnostic.secondary.iter())
        .any(|label| label.message.contains("expanded from macro 'fail_macro'")));

    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn proc_macro_expansion_appends_missing_eof_to_generated_tokens() {
    let config = test_config();
    let generated_tokens = vec![
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Ident("main".to_string())),
        Token::from(TokenType::Equal),
        Token::from(TokenType::Arrow),
        Token::from(TokenType::Number("0".to_string())),
        Token::from(TokenType::Eol),
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Eol),
    ];
    let (artifact, temp_dir) = proc_macro_artifact_with_response(
        "make_main",
        proc_macro::ProcMacroResponse::Expand {
            output: proc_macro::encode_tokens(&generated_tokens).unwrap(),
        },
    );
    let input_program = parse_string("%make_main", &config).unwrap();
    let context = MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact);

    let expanded = expand_macros_with_context(input_program, &context).unwrap();

    assert!(expanded.module.top_level_from_ident("main").is_some());

    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn persistent_proc_macro_worker_reuses_one_pid_across_invocations_and_cleans_up() {
    let config = test_config();
    let generated_tokens = vec![
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Ident("helper".to_string())),
        Token::from(TokenType::Equal),
        Token::from(TokenType::Arrow),
        Token::from(TokenType::Number("1".to_string())),
        Token::from(TokenType::Eol),
        Token::from(TokenType::Eof),
    ];
    let response = proc_macro::ProcMacroResponse::Expand {
        output: proc_macro::encode_tokens(&generated_tokens).unwrap(),
    };
    let (artifact, temp_dir) = proc_macro_artifact_with_response("emit_fn", response);
    let pid_log = artifact.executable.with_extension("pids");
    let pid: u32 = {
        let context =
            MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact.clone());
        let first =
            expand_macros_with_context(parse_string("%emit_fn", &config).unwrap(), &context);
        assert!(first.is_ok(), "{:?}", first.err());
        let second =
            expand_macros_with_context(parse_string("%emit_fn", &config).unwrap(), &context);
        assert!(second.is_ok(), "{:?}", second.err());
        assert_eq!(context.active_proc_macro_worker_count(), 1);

        let pids: Vec<String> = fs::read_to_string(&pid_log)
            .unwrap()
            .lines()
            .map(ToString::to_string)
            .collect();
        assert_eq!(pids.len(), 2);
        assert_eq!(
            pids[0], pids[1],
            "both invocations must hit the same worker PID"
        );
        pids[0].parse().unwrap()
    };

    // Dropping MacroExpansionContext closes stdin cleanly so the worker exits without lingering.
    #[cfg(unix)]
    {
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        let status_file = proc_dir.join("stat");
        if let Ok(stat) = fs::read_to_string(status_file) {
            panic!("worker pid {pid} still present after context drop: {stat}");
        }
    }
    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn persistent_proc_macro_deadline_includes_blocked_request_write() {
    let response = proc_macro::ProcMacroResponse::Expand { output: Vec::new() };
    let (artifact, dir) = proc_macro_artifact_with_response("stalled", response);
    fs::write(artifact.executable.with_extension("behavior"), "stall_before_read").unwrap();
    let request = proc_macro::ProcMacroRequest {
        protocol_version: proc_macro::PROC_MACRO_PROTOCOL_VERSION,
        compiler_version: env!("CARGO_PKG_VERSION").into(),
        macro_name: "stalled".into(),
        macro_identity: "stalled".into(),
        source_module: None,
        expansion_id: None,
        input: vec![0; 900_000],
    };
    let response = proc_macro::run_proc_macro_process(
        &artifact,
        &request,
        std::time::Duration::from_millis(100),
    )
    .unwrap();
    assert!(matches!(response, proc_macro::ProcMacroResponse::Diagnostics { messages }
        if messages.iter().any(|message| message.contains("timed out"))));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn persistent_proc_macro_worker_recovers_after_timeout_and_crash() {
    let generated_tokens = vec![
        Token::from(TokenType::Indent(0)),
        Token::from(TokenType::Ident("ok_fn".to_string())),
        Token::from(TokenType::Equal),
        Token::from(TokenType::Arrow),
        Token::from(TokenType::Number("7".to_string())),
        Token::from(TokenType::Eol),
        Token::from(TokenType::Eof),
    ];
    let response = proc_macro::ProcMacroResponse::Expand {
        output: proc_macro::encode_tokens(&generated_tokens).unwrap(),
    };
    let (artifact, temp_dir) = proc_macro_artifact_with_response("resilient", response);
    let behavior_path = artifact.executable.with_extension("behavior");

    let mut config = test_config();
    config.proc_macro_timeout = Some(std::time::Duration::from_millis(50));
    let context = MacroExpansionContext::new(&config).with_proc_macro_artifact(artifact.clone());

    fs::write(&behavior_path, "sleep").unwrap();
    let timed_out =
        expand_macros_with_context(parse_string("%resilient", &config).unwrap(), &context)
            .expect_err("sleeping proc macro should time out");
    assert!(
        timed_out.0.iter().any(|d| d.message.contains("timed out")),
        "{:?}",
        timed_out.0
    );
    assert_eq!(context.active_proc_macro_worker_count(), 0);

    fs::write(&behavior_path, "crash").unwrap();
    let crashed =
        expand_macros_with_context(parse_string("%resilient", &config).unwrap(), &context)
            .expect_err("crashing proc macro should emit diagnostic");
    assert!(
        crashed
            .0
            .iter()
            .any(|d| d.message.contains("Proc macro 'resilient' failed")),
        "{:?}",
        crashed.0
    );
    assert_eq!(context.active_proc_macro_worker_count(), 0);

    fs::remove_file(&behavior_path).unwrap();
    let recovered =
        expand_macros_with_context(parse_string("%resilient", &config).unwrap(), &context)
            .expect("worker pool should respawn cleanly after failure");
    assert!(recovered.module.top_level_from_ident("ok_fn").is_some());
    assert_eq!(context.active_proc_macro_worker_count(), 1);

    let _ = fs::remove_dir_all(temp_dir);
}
