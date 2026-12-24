//! Which documents stay on the local network.

use std::net::IpAddr;

use unicode_normalization::UnicodeNormalization;
use url::{Host, Url};

use crate::models::knowledge::{AiProvider, AiProviderKind};
use crate::utils::accents::plain_words;

/// Where a paper says what it is: its file name and first lines.
const HEADING_CHARS: usize = 600;

/// Identity papers, civil status papers, health records and bank statements, by their headings
/// in Vietnamese and English, accents removed as OCR often loses them.
const PRIVATE_HEADINGS: [&str; 26] = [
    "can cuoc",
    "chung minh nhan dan",
    "ho chieu",
    "passport",
    "identity card",
    "giay khai sinh",
    "trich luc khai sinh",
    "birth certificate",
    "chung nhan ket hon",
    "giay chung tu",
    "trich luc khai tu",
    "so ho khau",
    "ly lich tu phap",
    "so yeu ly lich",
    "benh an",
    "giay ra vien",
    "kham suc khoe",
    "ket qua xet nghiem",
    "don thuoc",
    "medical record",
    "bao hiem y te",
    "so bao hiem xa hoi",
    "sao ke",
    "bank statement",
    "di chuc",
    "to khai can cuoc",
];

pub fn looks_private(name: &str, text: &str) -> bool {
    let heading: String = text.nfc().take(HEADING_CHARS).collect();
    let heading = format!(" {} {} ", plain_words(name), plain_words(&heading));
    PRIVATE_HEADINGS
        .iter()
        .any(|h| heading.contains(&format!(" {h} ")))
}

/// Whether documents given to the provider stay on this machine or its local network.
pub fn is_local(provider: &AiProvider) -> bool {
    !runs_in_the_cloud(&provider.model) && is_local_address(provider)
}

/// Ollama passes models named like "gpt-oss:120b-cloud" or "glm-4.6:cloud" on to its own servers.
fn runs_in_the_cloud(model: &str) -> bool {
    let model = model.trim().to_lowercase();
    model
        .rsplit_once(':')
        .is_some_and(|(_, tag)| tag == "cloud" || tag.ends_with("-cloud"))
}

fn is_local_address(provider: &AiProvider) -> bool {
    let kind = AiProviderKind::parse(&provider.kind).unwrap_or(AiProviderKind::OpenaiCompatible);
    let url = provider
        .base_url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or(kind.default_base_url());
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let ip = match url.host() {
        Some(Host::Ipv4(ip)) => IpAddr::V4(ip),
        Some(Host::Ipv6(ip)) => IpAddr::V6(ip),
        // A name without a dot is a container or a machine on the network.
        Some(Host::Domain(name)) => {
            let ending = [".local", ".internal", ".lan", ".home.arpa", ".localhost"];
            return !name.contains('.') || ending.iter().any(|e| name.ends_with(e));
        }
        None => return false,
    };
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_papers_are_known_by_their_heading() {
        let national = "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\nCĂN CƯỚC CÔNG DÂN\nSố: 001...";
        assert!(looks_private("scan1.jpg", national));
        assert!(looks_private("Ho_Chieu-An.pdf", ""));
        assert!(looks_private("x.pdf", "BẢN SAO GIẤY  KHAI SINH"));
        // macOS writes an accent as a character of its own.
        let decomposed: String = national.nfd().collect();
        assert!(looks_private("scan1.jpg", &decomposed));
        // A contract naming its parties by ID number is not an identity paper.
        let contract = format!(
            "HỢP ĐỒNG THUÊ NHÀ {} căn cước công dân số 001",
            "x ".repeat(400)
        );
        assert!(!looks_private("hop dong.pdf", &contract));
        assert!(!looks_private("báo cáo.pdf", "Bế mạc hội nghị"));
    }

    fn local_ollama() -> AiProvider {
        AiProvider {
            id: uuid::Uuid::nil(),
            name: String::new(),
            kind: AiProviderKind::Ollama.as_str().into(),
            base_url: None,
            api_key: None,
            model: String::new(),
            is_active: true,
            auto_analyze: true,
            auto_rename: false,
            create_labels: false,
            extract_facts: true,
            send_private: false,
            max_input_chars: 1000,
            concurrency: 1,
        }
    }

    #[test]
    fn only_addresses_on_the_local_network_are_local() {
        let provider = |kind: AiProviderKind, url: Option<&str>| AiProvider {
            kind: kind.as_str().into(),
            base_url: url.map(Into::into),
            ..local_ollama()
        };
        use AiProviderKind::{Anthropic, Ollama, OpenaiCompatible};
        for (kind, url) in [
            (Ollama, None),
            (Ollama, Some("http://ollama:11434")),
            (OpenaiCompatible, Some("http://192.168.1.5:1234/v1")),
            (OpenaiCompatible, Some("http://[::1]:1234/v1")),
            (Ollama, Some("http://nas.local:11434")),
        ] {
            assert!(is_local(&provider(kind, url)), "{url:?}");
        }
        for (kind, url) in [
            (Anthropic, None),
            (OpenaiCompatible, None),
            (Ollama, Some("https://ollama.example.com")),
            (OpenaiCompatible, Some("http://8.8.8.8/v1")),
            (OpenaiCompatible, Some("nonsense")),
        ] {
            assert!(!is_local(&provider(kind, url)), "{url:?}");
        }
    }

    #[test]
    fn a_model_ollama_passes_on_to_its_cloud_is_not_local() {
        let with_model = |model: &str| AiProvider {
            model: model.into(),
            ..local_ollama()
        };
        for model in ["qwen3:4b", "cloud-notes:7b", "llama3.2"] {
            assert!(is_local(&with_model(model)), "{model}");
        }
        for model in ["gpt-oss:120b-cloud", "GLM-4.6:Cloud", " minimax-m2:cloud "] {
            assert!(!is_local(&with_model(model)), "{model}");
        }
    }
}
