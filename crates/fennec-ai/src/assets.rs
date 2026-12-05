//! What the `ai` module downloads: pinned in Fennec, updated with Fennec
//! releases (spec, "Install and clean-up"). Values from the ticket 01
//! benchmark.

use serde::Serialize;

/// A user-facing option of the module that needs downloaded files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Feature {
    SemanticSearch,
    Explanations,
}

impl Feature {
    pub const ALL: [Feature; 2] = [Feature::SemanticSearch, Feature::Explanations];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// A zip extracted to `bin\<dir>\`, then deleted.
    Zip { dir: &'static str },
    /// A file kept as is in `models\`.
    Model,
}

/// One pinned download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    /// Stable id, shown in progress events.
    pub id: &'static str,
    /// File name on disk (the zip while it downloads, or the model).
    pub file_name: &'static str,
    pub url: &'static str,
    /// Lowercase hex SHA-256 of the downloaded file.
    pub sha256: &'static str,
    /// Size of the downloaded file, in bytes.
    pub size: u64,
    pub kind: AssetKind,
    /// The options that need it: it is kept while one of them is on.
    pub needed_by: &'static [Feature],
}

/// llama.cpp `b12774` (release v1.1.0), Vulkan build for Windows x64. It
/// also holds the CPU backends: no other download for the CPU fallback.
pub const LLAMA_SERVER: Asset = Asset {
    id: "llama-server",
    file_name: "llama-b12774-bin-win-vulkan-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-vulkan-x64.zip",
    sha256: "d29a16265d26ef7598209caaf1a544cbfa6abe2858c24b0ce4ae6bff87a76f22",
    size: 39_160_850,
    kind: AssetKind::Zip { dir: "b12774" },
    needed_by: &[Feature::SemanticSearch, Feature::Explanations],
};

/// embeddinggemma-2 Q8_0 (Apache 2.0), 768-dimension vectors.
pub const EMBEDDING_MODEL: Asset = Asset {
    id: "embedding-model",
    file_name: "embeddinggemma-2-Q8_0.gguf",
    url: "https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/main/embeddinggemma-2-Q8_0.gguf",
    sha256: "2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135",
    size: 309_855_456,
    kind: AssetKind::Model,
    needed_by: &[Feature::SemanticSearch],
};

/// Qwen3-4B-Instruct-2507 Q4_K_M (Apache 2.0), the explanation model chosen
/// by the ticket 09 benchmark. Non-thinking by design; placed on the GPU by
/// `--fit` as far as free VRAM allows.
pub const LLM_MODEL: Asset = Asset {
    id: "llm-model",
    file_name: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
    size: 2_497_281_120,
    kind: AssetKind::Model,
    needed_by: &[Feature::Explanations],
};

/// Every pinned asset.
pub const ASSETS: &[Asset] = &[LLAMA_SERVER, EMBEDDING_MODEL, LLM_MODEL];

/// The assets needed by at least one of `features`, in download order.
pub fn needed(assets: &'static [Asset], features: &[Feature]) -> Vec<&'static Asset> {
    assets
        .iter()
        .filter(|a| a.needed_by.iter().any(|f| features.contains(f)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_shared_and_each_model_belongs_to_its_option() {
        let ids = |f: &[Feature]| needed(ASSETS, f).iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(
            ids(&[Feature::SemanticSearch]),
            ["llama-server", "embedding-model"]
        );
        assert_eq!(ids(&[Feature::Explanations]), ["llama-server", "llm-model"]);
        assert!(ids(&[]).is_empty());
    }

    #[test]
    fn pinned_values_are_well_formed() {
        for a in ASSETS {
            assert_eq!(a.sha256.len(), 64, "{}", a.id);
            assert!(
                a.sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            assert!(a.url.starts_with("https://") && a.url.ends_with(a.file_name));
            assert!(a.size > 0 && !a.needed_by.is_empty());
        }
    }
}
