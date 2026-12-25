//! Per-app GPU preference environment variables for hybrid Intel/NVIDIA laptops.
//!
//! These environment variables are **preferences** for programs that follow them
//! (such as OpenGL, EGL, and Vulkan loaders), not a lock: a program can still
//! open the other graphics card directly.

use std::path::{Path, PathBuf};

/// Which graphics card an app prefers on a hybrid Intel/NVIDIA system.
///
/// Selecting a GPU sets loader preferences (OpenGL, EGL, and Vulkan) when
/// launching the app. It is not a hard lock: a program can still open the
/// other card directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuChoice {
    /// Let the system and drivers decide (no GPU preference variables added).
    #[default]
    Auto,
    /// Prefer the Intel integrated GPU.
    Intel,
    /// Prefer the NVIDIA discrete GPU.
    Nvidia,
}

impl GpuChoice {
    /// Parses a lowercase preference name (`"auto"`, `"hybrid"`, `"intel"`, `"nvidia"`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "auto" | "hybrid" => Some(Self::Auto),
            "intel" => Some(Self::Intel),
            "nvidia" => Some(Self::Nvidia),
            _ => None,
        }
    }

    /// Returns the canonical lowercase name for this GPU choice.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Intel => "intel",
            Self::Nvidia => "nvidia",
        }
    }
}

/// Directories searched for vendor-specific EGL and Vulkan driver files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuFiles {
    /// Directory containing GLVND EGL vendor JSON files (e.g. `10_nvidia.json`, `50_mesa.json`).
    pub egl_vendor_dir: PathBuf,
    /// Directory containing Vulkan ICD JSON files (e.g. `intel_icd.json`).
    pub vulkan_icd_dir: PathBuf,
}

impl Default for GpuFiles {
    fn default() -> Self {
        Self {
            egl_vendor_dir: PathBuf::from("/usr/share/glvnd/egl_vendor.d"),
            vulkan_icd_dir: PathBuf::from("/usr/share/vulkan/icd.d"),
        }
    }
}

/// Builds the environment variable `(name, value)` pairs for launching an app
/// with the requested GPU preference.
///
/// The returned variables are preferences for OpenGL, EGL, and Vulkan loaders
/// in programs that honour them, not a lock: a program can still open the
/// other card directly.
///
/// Returned entries are in a deterministic order with no duplicate variable
/// names. Any driver file path that is not valid UTF-8 is skipped.
pub fn launch_env(choice: GpuChoice, files: &GpuFiles) -> Vec<(String, String)> {
    let mut env = Vec::new();
    match choice {
        GpuChoice::Auto => {}
        GpuChoice::Nvidia => {
            env.push(("__NV_PRIME_RENDER_OFFLOAD".to_owned(), "1".to_owned()));
            env.push(("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "nvidia".to_owned()));
            env.push(("__VK_LAYER_NV_optimus".to_owned(), "NVIDIA_only".to_owned()));
            push_if_file(
                &mut env,
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                &files.egl_vendor_dir,
                "10_nvidia.json",
            );
        }
        GpuChoice::Intel => {
            env.push(("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "mesa".to_owned()));
            env.push((
                "__VK_LAYER_NV_optimus".to_owned(),
                "non_NVIDIA_only".to_owned(),
            ));
            push_if_file(
                &mut env,
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                &files.egl_vendor_dir,
                "50_mesa.json",
            );
            push_if_file(
                &mut env,
                "VK_DRIVER_FILES",
                &files.vulkan_icd_dir,
                "intel_icd.json",
            );
        }
    }
    env
}

fn push_if_file(env: &mut Vec<(String, String)>, var_name: &str, dir: &Path, file_name: &str) {
    let path = dir.join(file_name);
    if path.is_file()
        && let Some(path_str) = path.to_str()
    {
        env.push((var_name.to_owned(), path_str.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    struct TempDirs {
        root: PathBuf,
        egl_vendor_dir: PathBuf,
        vulkan_icd_dir: PathBuf,
    }

    impl TempDirs {
        fn new(test_name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "zohara_gpu_test_{}_{}",
                std::process::id(),
                test_name
            ));
            let _ = fs::remove_dir_all(&root);
            let egl_vendor_dir = root.join("egl_vendor.d");
            let vulkan_icd_dir = root.join("vulkan_icd.d");
            fs::create_dir_all(&egl_vendor_dir).unwrap();
            fs::create_dir_all(&vulkan_icd_dir).unwrap();
            Self {
                root,
                egl_vendor_dir,
                vulkan_icd_dir,
            }
        }

        fn gpu_files(&self) -> GpuFiles {
            GpuFiles {
                egl_vendor_dir: self.egl_vendor_dir.clone(),
                vulkan_icd_dir: self.vulkan_icd_dir.clone(),
            }
        }
    }

    impl Drop for TempDirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn from_name_accepts_valid_and_rejects_invalid() {
        assert_eq!(GpuChoice::from_name("auto"), Some(GpuChoice::Auto));
        assert_eq!(GpuChoice::from_name("hybrid"), Some(GpuChoice::Auto));
        assert_eq!(GpuChoice::from_name("intel"), Some(GpuChoice::Intel));
        assert_eq!(GpuChoice::from_name("nvidia"), Some(GpuChoice::Nvidia));

        assert_eq!(GpuChoice::from_name(""), None);
        assert_eq!(GpuChoice::from_name("NVIDIA"), None);
        assert_eq!(GpuChoice::from_name("gpu0"), None);
        assert_eq!(GpuChoice::from_name(" intel"), None);
    }

    #[test]
    fn name_round_trips() {
        for (choice, expected) in [
            (GpuChoice::Auto, "auto"),
            (GpuChoice::Intel, "intel"),
            (GpuChoice::Nvidia, "nvidia"),
        ] {
            let name = choice.name();
            assert_eq!(name, expected);
            assert_eq!(GpuChoice::from_name(name), Some(choice));
        }
    }

    #[test]
    fn auto_is_empty() {
        let dirs = TempDirs::new("auto_is_empty");
        fs::write(dirs.egl_vendor_dir.join("10_nvidia.json"), "{}").unwrap();
        fs::write(dirs.egl_vendor_dir.join("50_mesa.json"), "{}").unwrap();
        fs::write(dirs.vulkan_icd_dir.join("intel_icd.json"), "{}").unwrap();

        assert!(launch_env(GpuChoice::Auto, &dirs.gpu_files()).is_empty());
    }

    #[test]
    fn nvidia_without_files_has_three_base_vars() {
        let dirs = TempDirs::new("nvidia_without_files");
        let env = launch_env(GpuChoice::Nvidia, &dirs.gpu_files());

        assert_eq!(
            env,
            vec![
                ("__NV_PRIME_RENDER_OFFLOAD".to_owned(), "1".to_owned()),
                ("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "nvidia".to_owned()),
                ("__VK_LAYER_NV_optimus".to_owned(), "NVIDIA_only".to_owned()),
            ]
        );
    }

    #[test]
    fn nvidia_with_egl_file_adds_egl_var() {
        let dirs = TempDirs::new("nvidia_with_egl_file");
        let nvidia_egl = dirs.egl_vendor_dir.join("10_nvidia.json");
        fs::write(&nvidia_egl, "{}").unwrap();

        let env = launch_env(GpuChoice::Nvidia, &dirs.gpu_files());

        assert_eq!(
            env,
            vec![
                ("__NV_PRIME_RENDER_OFFLOAD".to_owned(), "1".to_owned()),
                ("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "nvidia".to_owned()),
                ("__VK_LAYER_NV_optimus".to_owned(), "NVIDIA_only".to_owned()),
                (
                    "__EGL_VENDOR_LIBRARY_FILENAMES".to_owned(),
                    nvidia_egl.to_str().unwrap().to_owned(),
                ),
            ]
        );
    }

    #[test]
    fn intel_without_files_has_two_base_vars() {
        let dirs = TempDirs::new("intel_without_files");
        let env = launch_env(GpuChoice::Intel, &dirs.gpu_files());

        assert_eq!(
            env,
            vec![
                ("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "mesa".to_owned()),
                (
                    "__VK_LAYER_NV_optimus".to_owned(),
                    "non_NVIDIA_only".to_owned(),
                ),
            ]
        );
    }

    #[test]
    fn intel_with_both_files_adds_both_vars() {
        let dirs = TempDirs::new("intel_with_both_files");
        let mesa_egl = dirs.egl_vendor_dir.join("50_mesa.json");
        let intel_icd = dirs.vulkan_icd_dir.join("intel_icd.json");
        fs::write(&mesa_egl, "{}").unwrap();
        fs::write(&intel_icd, "{}").unwrap();

        let env = launch_env(GpuChoice::Intel, &dirs.gpu_files());

        assert_eq!(
            env,
            vec![
                ("__GLX_VENDOR_LIBRARY_NAME".to_owned(), "mesa".to_owned()),
                (
                    "__VK_LAYER_NV_optimus".to_owned(),
                    "non_NVIDIA_only".to_owned(),
                ),
                (
                    "__EGL_VENDOR_LIBRARY_FILENAMES".to_owned(),
                    mesa_egl.to_str().unwrap().to_owned(),
                ),
                (
                    "VK_DRIVER_FILES".to_owned(),
                    intel_icd.to_str().unwrap().to_owned(),
                ),
            ]
        );
    }

    #[test]
    fn no_duplicate_names_and_no_newlines_or_nul_in_values() {
        let dirs = TempDirs::new("invariants");
        fs::write(dirs.egl_vendor_dir.join("10_nvidia.json"), "{}").unwrap();
        fs::write(dirs.egl_vendor_dir.join("50_mesa.json"), "{}").unwrap();
        fs::write(dirs.vulkan_icd_dir.join("intel_icd.json"), "{}").unwrap();

        let empty_dirs = TempDirs::new("invariants_empty");

        for files in [dirs.gpu_files(), empty_dirs.gpu_files()] {
            for choice in [GpuChoice::Auto, GpuChoice::Intel, GpuChoice::Nvidia] {
                let env = launch_env(choice, &files);
                let mut seen = HashSet::new();
                for (key, value) in &env {
                    assert!(
                        seen.insert(key.as_str()),
                        "duplicate env var {key} for {choice:?}"
                    );
                    assert!(
                        !value.contains('\n') && !value.contains('\r') && !value.contains('\0'),
                        "unsafe control character in {key}={value:?}"
                    );
                }
            }
        }
    }
}
