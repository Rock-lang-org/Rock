pub(crate) mod support {
    use std::ffi::OsStr;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::package::Package;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    pub(crate) fn temp_test_dir(name: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = dunce::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "rock_workspace_{}_{}_{}",
                name,
                std::process::id(),
                id
            ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(crate) fn write_package(
        root: &Path,
        name: &str,
        lib_path: &str,
        deps: &[(&str, String)],
        source: &str,
    ) {
        write_package_with_options(root, name, lib_path, deps, source, false);
    }

    pub(crate) fn write_package_with_options(
        root: &Path,
        name: &str,
        lib_path: &str,
        deps: &[(&str, String)],
        source: &str,
        no_std: bool,
    ) {
        let target = if Path::new(lib_path).file_name() == Some(OsStr::new("main.rk")) {
            "[[bin]]"
        } else {
            "[lib]"
        };
        let mut manifest = format!(
            "[crate]\nname = \"{}\"\nversion = \"0.1.0\"\nno_std = {}\n\n{}\npath = \"{}\"\n",
            name, no_std, target, lib_path
        );

        if !deps.is_empty() {
            manifest.push_str("\n[dependencies]\n");
            for (dep_name, dep_path) in deps {
                manifest.push_str(&format!("{} = {{ path = '{}' }}\n", dep_name, dep_path));
            }
        }

        fs::create_dir_all(root).unwrap();
        fs::write(root.join("rock.toml"), manifest).unwrap();

        let lib_file = root.join(lib_path);
        if let Some(parent) = lib_file.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(lib_file, source).unwrap();
    }

    pub(crate) fn load_package(root: PathBuf) -> Package {
        Package::load(root).unwrap()
    }
}
