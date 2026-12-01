mod args;
mod commands;

use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use orrery_core::Error;
use orrery_core::engine::Backends;
use orrery_core::mcp::{McpConnector, RmcpConnector};
use orrery_core::security::{LazySecretStore, SecretRedactor, SecretStore};

use crate::args::Cli;
use crate::commands::{CliContext, dispatch, exit_code_for, render_error};

fn trim_line_end_in_place(mut s: String) -> String {
    let len = s.trim_end_matches(['\r', '\n']).len();
    s.truncate(len);
    s
}

fn read_secret_from_reader<R: BufRead>(reader: &mut R) -> orrery_core::Result<String> {
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|source| Error::Io {
        path: PathBuf::from("<stdin>"),
        source,
    })?;
    Ok(trim_line_end_in_place(line))
}

fn read_secret_from_stdin() -> orrery_core::Result<String> {
    read_secret_from_reader(&mut std::io::stdin().lock())
}

fn read_secret_input() -> orrery_core::Result<String> {
    if std::io::stdin().is_terminal() {
        let value = rpassword::prompt_password("Secret: ").map_err(|source| Error::Io {
            path: PathBuf::from("<tty>"),
            source,
        })?;
        Ok(trim_line_end_in_place(value))
    } else {
        read_secret_from_stdin()
    }
}

fn format_cli_error(err: &Error) -> String {
    let rendered = render_error(err);
    SecretRedactor::new()
        .redact(&rendered)
        .unwrap_or_else(|_| "[error text withheld: redactor unavailable]".to_string())
}

fn build_real_context() -> CliContext {
    let secrets: Arc<dyn SecretStore> = Arc::new(LazySecretStore::os_keyring());
    let secrets_for_backends = Arc::clone(&secrets);
    let secrets_for_mcp = Arc::clone(&secrets);

    CliContext {
        out: Box::new(std::io::stdout()),
        err: Box::new(std::io::stderr()),
        secrets,
        read_secret: Box::new(read_secret_input),
        make_backends: Box::new(move |project, config_home| {
            Backends::real_with_config_home(
                project,
                config_home.map(Path::to_path_buf),
                Arc::clone(&secrets_for_backends),
            )
        }),
        make_mcp_connector: Box::new(move |project| {
            Ok(Arc::new(RmcpConnector {
                secrets: Arc::clone(&secrets_for_mcp),
                project_root: project.to_path_buf(),
                search_path: std::env::var_os("PATH"),
                stream: std::sync::OnceLock::new(),
            }) as Arc<dyn McpConnector>)
        }),
        config_home: None,
    }
}

async fn run_cli(cli: Cli, ctx: &mut CliContext) -> ExitCode {
    let project = cli.project.clone();
    let command = cli.into_command();

    match dispatch(command, &project, ctx).await {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            let _ = writeln!(ctx.err, "{}", format_cli_error(&err));
            ExitCode::from(exit_code_for(&err))
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(e) = cli.validate() {
        e.exit();
    }

    let mut ctx = build_real_context();
    run_cli(cli, &mut ctx).await
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Read, Write};
    use std::sync::Mutex;

    use orrery_core::security::{InMemorySecretStore, REDACTED};
    use tempfile::TempDir;

    use super::*;

    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl SharedBuf {
        fn contents(&self) -> String {
            let guard = self.0.lock().expect("lock buffer");
            String::from_utf8_lossy(&guard).into_owned()
        }
    }

    impl Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("lock buffer").extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailingBufRead;

    impl Read for FailingBufRead {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("simulated stdin read failure"))
        }
    }

    impl BufRead for FailingBufRead {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            Err(io::Error::other("simulated stdin read failure"))
        }

        fn consume(&mut self, _amt: usize) {}
    }

    fn make_test_context(config_home: PathBuf) -> (CliContext, SharedBuf, SharedBuf) {
        let out = SharedBuf::default();
        let err = SharedBuf::default();
        let ctx = CliContext {
            out: Box::new(out.clone()),
            err: Box::new(err.clone()),
            secrets: Arc::new(InMemorySecretStore::new()),
            read_secret: Box::new(|| Ok("test-secret".to_string())),
            make_backends: Box::new(|_, _| {
                Err(Error::Security {
                    message: "backends not configured in unit test".to_string(),
                })
            }),
            make_mcp_connector: Box::new(|_| {
                Err(Error::Security {
                    message: "mcp connector not configured in unit test".to_string(),
                })
            }),
            config_home: Some(config_home),
        };
        (ctx, out, err)
    }

    #[test]
    fn trim_line_end_keeps_allocation() {
        let mut s = String::with_capacity(32);
        s.push_str("tok\r\n");
        let ptr = s.as_ptr();
        let out = trim_line_end_in_place(s);
        assert_eq!(out, "tok");
        assert_eq!(out.as_ptr(), ptr);
        assert_eq!(trim_line_end_in_place("plain".to_string()), "plain");
    }

    #[test]
    fn read_secret_from_reader_trims_crlf_and_lf() {
        let mut crlf = Cursor::new(b"tok-1\r\n");
        assert_eq!(
            read_secret_from_reader(&mut crlf).expect("read crlf secret"),
            "tok-1"
        );

        let mut lf = Cursor::new(b"tok-2\n");
        assert_eq!(
            read_secret_from_reader(&mut lf).expect("read lf secret"),
            "tok-2"
        );

        let mut failing = FailingBufRead;
        let err = read_secret_from_reader(&mut failing).expect_err("failing reader must err");
        assert!(matches!(err, Error::Io { path, .. } if path == Path::new("<stdin>")));
    }

    #[tokio::test]
    async fn run_cli_redacts_secret_in_fallback_error_and_sets_exit_code() {
        let dir = TempDir::new().expect("tempdir");
        let config_home = TempDir::new().expect("config_home");
        let (mut ctx, out, err) = make_test_context(config_home.path().to_path_buf());

        let token = "sk-test1234567890abcdef1234";
        let missing_project = dir.path().join(token);
        let cli = Cli::try_parse_from([
            "orrery",
            "--project",
            missing_project.to_str().expect("utf8 path"),
            "status",
        ])
        .expect("parse cli");

        let code = run_cli(cli, &mut ctx).await;
        assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(1)));
        assert!(out.contents().is_empty());

        let stderr = err.contents();
        assert!(
            stderr.contains(REDACTED),
            "expected redacted error output, got: {stderr:?}"
        );
        assert!(
            !stderr.contains(token),
            "raw token leaked into stderr: {stderr:?}"
        );
    }

    #[tokio::test]
    async fn run_cli_returns_success_exit_code_on_valid_command() {
        let dir = TempDir::new().expect("tempdir");
        let config_home = TempDir::new().expect("config_home");
        let (mut ctx, out, err) = make_test_context(config_home.path().to_path_buf());

        let cli = Cli::try_parse_from([
            "orrery",
            "--project",
            dir.path().to_str().expect("utf8 path"),
            "init",
            "--name",
            "unit-test",
        ])
        .expect("parse init cli");

        let code = run_cli(cli, &mut ctx).await;
        assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::SUCCESS));
        assert!(out.contents().contains("Initialized project 'unit-test'"));
        assert!(err.contents().is_empty());
    }

    #[test]
    fn build_real_context_and_format_cli_error_work() {
        let dir = TempDir::new().expect("tempdir");
        let config_home = TempDir::new().expect("config_home");

        let ctx = build_real_context();
        assert!(ctx.config_home.is_none());
        assert!((ctx.make_mcp_connector)(dir.path()).is_ok());
        assert!((ctx.make_backends)(dir.path(), Some(config_home.path())).is_err());

        let bearer_err = Error::Security {
            message: "auth failed with Bearer sk-test1234567890abcdef".to_string(),
        };
        let formatted = format_cli_error(&bearer_err);
        assert!(formatted.contains(REDACTED));
        assert!(!formatted.contains("sk-test1234567890abcdef"));
    }
}
