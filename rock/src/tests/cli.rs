use std::fs;

use rock_workspace::package::{BuildProfile, Package};

use crate::{
    cli::{Command, Config},
    commands::{expand_project, format_project},
};

use super::support::{run_isolated_test, temp_test_dir, write_package};

#[test]
fn test_lint_flags_are_forwarded_in_command_line_order() {
    use clap::CommandFactory;

    let matches = Config::command()
        .try_get_matches_from([
            "rock",
            "build",
            "-D",
            "unused",
            "--allow",
            "dead_code",
            "-W",
            "x",
        ])
        .unwrap();
    let (_, build) = matches.subcommand().unwrap();
    assert_eq!(
        crate::cli::ordered_lint_args(build),
        ["-D", "unused", "-A", "dead_code", "-W", "x"]
    );
}

#[test]
fn test_quiet_flag_is_global_and_off_by_default() {
    let config = <Config as clap::Parser>::try_parse_from(["rock", "build"]).unwrap();
    assert!(!config.quiet);
    let config = <Config as clap::Parser>::try_parse_from(["rock", "build", "--quiet"]).unwrap();
    assert!(config.quiet);
    let config = <Config as clap::Parser>::try_parse_from(["rock", "-q", "run"]).unwrap();
    assert!(config.quiet);
}

#[test]
fn test_new_command_requires_project_name() {
    let config = <Config as clap::Parser>::try_parse_from(["rock", "new", "hello-rock"]).unwrap();
    assert!(
        matches!(config.command, Command::New { project_name } if project_name == "hello-rock")
    );
    assert!(<Config as clap::Parser>::try_parse_from(["rock", "new"]).is_err());
}

#[test]
fn test_run_command_parses_trailing_args() {
    let config =
        <Config as clap::Parser>::try_parse_from(["rock", "run", "--", "--flag", "value"]).unwrap();

    match config.command {
        Command::Run { args, .. } => {
            assert_eq!(args, vec!["--flag".to_string(), "value".to_string()]);
        }
        command => panic!("Expected run command, got {:?}", command),
    }
}

#[test]
fn test_build_profiles_parse_for_build_check_and_run() {
    for command in ["build", "check", "run"] {
        for (flags, expected) in [
            (vec![], BuildProfile::Debug),
            (vec!["--debug"], BuildProfile::Debug),
            (vec!["--release"], BuildProfile::Release),
        ] {
            let mut args = vec!["rock", command];
            args.extend(flags);
            let config = <Config as clap::Parser>::try_parse_from(args).unwrap();
            let profile = match config.command {
                Command::Build(args) | Command::Check(args) => args.profile,
                Command::Run { profile, .. } => profile,
                other => panic!("Expected build profile, got {other:?}"),
            };
            assert_eq!(profile.selected(), expected);
        }
        for flags in [vec!["--debug", "--release"], vec!["--release", "--debug"]] {
            let mut args = vec!["rock", command];
            args.extend(flags);
            assert!(<Config as clap::Parser>::try_parse_from(args).is_err());
        }
    }
    let config = <Config as clap::Parser>::try_parse_from([
        "rock",
        "run",
        "--release",
        "--",
        "--debug",
        "--release",
    ])
    .unwrap();
    match config.command {
        Command::Run { profile, args, .. } => {
            assert_eq!(profile.selected(), BuildProfile::Release);
            assert_eq!(args, ["--debug", "--release"]);
        }
        other => panic!("Expected run command, got {other:?}"),
    }
}

#[test]
fn test_run_selects_a_named_binary_and_preserves_trailing_arguments() {
    let config = <Config as clap::Parser>::try_parse_from([
        "rock",
        "run",
        "--bin",
        "server",
        "--release",
        "--",
        "--bin",
        "client",
    ])
    .unwrap();
    match config.command {
        Command::Run {
            profile, bin, args, ..
        } => {
            assert_eq!(profile.selected(), BuildProfile::Release);
            assert_eq!(bin.as_deref(), Some("server"));
            assert_eq!(args, ["--bin", "client"]);
        }
        other => panic!("expected run command, got {other:?}"),
    }
}

#[test]
fn test_numeric_optimization_flags_are_unknown() {
    for command in [None, Some("build"), Some("run")] {
        for flags in [
            vec!["-O"],
            vec!["-O", "0"],
            vec!["-O", "3"],
            vec!["-O0"],
            vec!["-O1"],
            vec!["-O2"],
            vec!["-O3"],
            vec!["--opt-level"],
            vec!["--opt-level", "3"],
            vec!["--opt-level=0"],
            vec!["--opt-level=3"],
        ] {
            let mut args = vec!["rock"];
            args.extend(command);
            args.extend(flags);
            let error = <Config as clap::Parser>::try_parse_from(args).unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
        }
        let mut cli = <Config as clap::CommandFactory>::command();
        let help = match command {
            Some(name) => cli.find_subcommand_mut(name).unwrap().render_long_help(),
            None => cli.render_long_help(),
        }
        .to_string();
        assert!(!help.contains("-O"));
        assert!(!help.contains("--opt-level"));
    }
}

#[test]
fn test_unimplemented_test_command_is_not_exposed() {
    assert!(<Config as clap::Parser>::try_parse_from(["rock", "test"]).is_err());
}

#[test]
fn test_artifact_command_is_not_exposed() {
    assert!(<Config as clap::Parser>::try_parse_from(["rock", "artifact"]).is_err());
    let cli = <Config as clap::CommandFactory>::command();
    assert!(!cli
        .get_subcommands()
        .any(|command| command.get_name() == "artifact"));
}

#[test]
fn test_format_project_formats_entry_file_with_rockc() {
    if run_isolated_test(
        "tests::cli::test_format_project_formats_entry_file_with_rockc",
        &[],
    ) {
        return;
    }
    let temp_dir = temp_test_dir("format_project");
    write_package(
        &temp_dir,
        "format_app",
        "src/main.rk",
        &[],
        "main  =  ->\n    0\n",
    );
    let entry_file = temp_dir.join("src/main.rk");
    let previous_dir = std::env::current_dir().unwrap();

    std::env::set_current_dir(&temp_dir).unwrap();
    let result = format_project();
    std::env::set_current_dir(previous_dir).unwrap();

    result.unwrap();
    let formatted = fs::read_to_string(&entry_file).unwrap();
    assert!(formatted.contains("main = ->"));
    assert_ne!(formatted, "main  =  ->\n    0\n");

    let _ = fs::remove_dir_all(temp_dir);
}

#[test]
fn test_expand_project_with_dependency_does_not_require_artifacts() {
    if run_isolated_test(
        "tests::cli::test_expand_project_with_dependency_does_not_require_artifacts",
        &[],
    ) {
        return;
    }
    let temp_dir = temp_test_dir("expand_project_dep");
    let dep = temp_dir.join("dep");
    let app = temp_dir.join("app");

    write_package(&dep, "dep", "lib.rk", &[], "answer = -> 5\n< answer\n");
    write_package(
        &app,
        "app",
        "src/main.rk",
        &[("dep", dep.display().to_string())],
        "> dep::answer\n\nmain = -> answer!\n",
    );
    let dep_package = Package::load(dep.clone()).unwrap();
    let previous_dir = std::env::current_dir().unwrap();

    std::env::set_current_dir(&app).unwrap();
    let result = expand_project();
    std::env::set_current_dir(previous_dir).unwrap();

    result.unwrap();
    assert!(!dep_package.artifact_path().exists());

    let _ = fs::remove_dir_all(temp_dir);
}
