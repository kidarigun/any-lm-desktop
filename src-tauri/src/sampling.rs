//! 샘플링 값(temperature·top_p·top_k·min_p) 정하기(결정 0020).
//!
//! 로컬 서버마다 기본 샘플링 값이 달라(llama.cpp 서버는 모델과 상관없이 temperature 0.8 등),
//! 같은 모델도 공급자에 따라 답의 품질이 달라진다. 그래서 모델 계열이 알려 준 권장값을 요청에 싣는다.
//! 모르는 계열은 아무것도 싣지 않아 서버 기본값을 따른다.
//! `presence_penalty`는 여기서 정하지 않는다(반복 대응과 함께 `agent::thinking_presence_penalty`가 정한다, 결정 0017).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::store::ModelPref;

/// 요청에 실을 샘플링 값. 비운 항목은 보내지 않는다(서버 기본값).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SamplingValues {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub min_p: Option<f64>,
}

impl SamplingValues {
    const fn new(temperature: f64, top_p: f64, top_k: Option<u32>, min_p: Option<f64>) -> Self {
        Self { temperature: Some(temperature), top_p: Some(top_p), top_k, min_p }
    }

    pub fn is_empty(&self) -> bool {
        self.temperature.is_none() && self.top_p.is_none() && self.top_k.is_none() && self.min_p.is_none()
    }

    /// 범위를 벗어난 값은 버린다(서버가 400으로 거절하지 않게).
    pub fn sanitized(&self) -> Self {
        Self {
            temperature: self.temperature.filter(|v| v.is_finite() && (0.0..=2.0).contains(v)),
            top_p: self.top_p.filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0),
            top_k: self.top_k.filter(|v| *v <= 1000),
            min_p: self.min_p.filter(|v| v.is_finite() && (0.0..=1.0).contains(v)),
        }
    }

    /// OpenAI 형식 요청 본문에 싣는다. Ollama는 `providers::ollama`가 `options`로 옮긴다.
    pub fn apply(&self, body: &mut Value) {
        if let Some(v) = self.temperature {
            body["temperature"] = json!(v);
        }
        if let Some(v) = self.top_p {
            body["top_p"] = json!(v);
        }
        if let Some(v) = self.top_k {
            body["top_k"] = json!(v);
        }
        if let Some(v) = self.min_p {
            body["min_p"] = json!(v);
        }
    }
}

/// 권장값을 아는 모델 계열
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Qwen3.5 · Qwen3.6
    Qwen35,
    /// Qwen3(2025년판, Coder·Instruct-2507 포함)
    Qwen3,
    Gemma,
    GptOss,
    Llama,
    MistralSmall,
    DeepseekR1,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::Qwen35 => "Qwen3.5 / Qwen3.6",
            Family::Qwen3 => "Qwen3",
            Family::Gemma => "Gemma",
            Family::GptOss => "gpt-oss",
            Family::Llama => "Llama",
            Family::MistralSmall => "Mistral Small",
            Family::DeepseekR1 => "DeepSeek-R1",
        }
    }
}

/// 모델 key와 표시 이름으로 계열을 찾는다. `qwen/qwen3.6-35b-a3b`, `qwen3.5:9b`, `Qwen3.5-9B-GGUF` 같은 이름을 모두 받는다.
pub fn family(key: &str, display_name: &str) -> Option<Family> {
    let name = format!("{} {}", key, display_name).to_lowercase().replace('_', "-");
    let has = |s: &str| name.contains(s);
    if has("qwen3.5") || has("qwen3.6") || has("qwen3-5") || has("qwen3-6") || has("qwen35") || has("qwen36") {
        Some(Family::Qwen35)
    } else if has("qwen3") {
        Some(Family::Qwen3)
    } else if has("gemma") {
        Some(Family::Gemma)
    } else if has("gpt-oss") {
        Some(Family::GptOss)
    } else if has("deepseek-r1") {
        Some(Family::DeepseekR1)
    } else if has("mistral-small") || has("mistral small") {
        Some(Family::MistralSmall)
    } else if has("llama-3") || has("llama3") {
        Some(Family::Llama)
    } else {
        None
    }
}

/// Qwen 모델이 이번 요청에서 생각하는지 어림한다.
/// 추론 선택지가 있으면 그 설정을 따르고, 없으면(OpenAI 호환 서버 등) 이름으로 가린다:
/// Coder·Instruct 판은 생각하지 않고, 그 밖의 Qwen3 계열은 기본으로 생각한다.
fn qwen_thinks(key: &str, display_name: &str, reasoning_options: &[String], reasoning_pref: Option<&str>) -> bool {
    let name = format!("{} {}", key, display_name).to_lowercase();
    if name.contains("coder") || name.contains("instruct") {
        return false;
    }
    if name.contains("thinking") {
        return true;
    }
    if reasoning_options.is_empty() {
        return true;
    }
    reasoning_pref != Some("off")
}

/// 계열 권장값. `task`는 프로젝트·코딩 화면(정확한 작업)인지다. 모르는 계열이면 `None`(서버 기본값).
///
/// 출처: Qwen3.5·Qwen3.6 모델 카드(생각 켬 일반 1.0/0.95/20/0, 정밀 작업 0.6/0.95/20/0, 생각 끔 0.7/0.8/20/0),
/// Qwen3 모델 카드(생각 켬 0.6/0.95/20/0, 끔 0.7/0.8/20/0), Gemma 3·4(1.0/0.95/64/0),
/// gpt-oss(1.0/1.0), Llama 3.x generation_config(0.6/0.9), Mistral Small 3.x(0.15), DeepSeek-R1(0.6/0.95).
pub fn recommended(
    key: &str,
    display_name: &str,
    reasoning_options: &[String],
    reasoning_pref: Option<&str>,
    task: bool,
) -> Option<SamplingValues> {
    let fam = family(key, display_name)?;
    Some(match fam {
        Family::Qwen35 => {
            if !qwen_thinks(key, display_name, reasoning_options, reasoning_pref) {
                SamplingValues::new(0.7, 0.8, Some(20), Some(0.0))
            } else if task {
                SamplingValues::new(0.6, 0.95, Some(20), Some(0.0))
            } else {
                SamplingValues::new(1.0, 0.95, Some(20), Some(0.0))
            }
        }
        Family::Qwen3 => {
            if qwen_thinks(key, display_name, reasoning_options, reasoning_pref) {
                SamplingValues::new(0.6, 0.95, Some(20), Some(0.0))
            } else {
                SamplingValues::new(0.7, 0.8, Some(20), Some(0.0))
            }
        }
        Family::Gemma => SamplingValues::new(1.0, 0.95, Some(64), Some(0.0)),
        Family::GptOss => SamplingValues::new(1.0, 1.0, None, None),
        Family::Llama => SamplingValues::new(0.6, 0.9, None, None),
        Family::MistralSmall => SamplingValues { temperature: Some(0.15), ..Default::default() },
        Family::DeepseekR1 => SamplingValues::new(0.6, 0.95, None, None),
    })
}

/// 이번 요청에 실을 값. 모델별 설정(`ModelPref.sampling`)이 방식을 고른다.
pub fn for_request(
    pref: Option<&ModelPref>,
    key: &str,
    display_name: &str,
    reasoning_options: &[String],
    reasoning_pref: Option<&str>,
    task: bool,
) -> Option<SamplingValues> {
    match pref.and_then(|p| p.sampling.as_deref()) {
        Some("server") => None,
        Some("custom") => pref
            .and_then(|p| p.custom_sampling)
            .map(|v| v.sanitized())
            .filter(|v| !v.is_empty()),
        _ => recommended(key, display_name, reasoning_options, reasoning_pref, task),
    }
}

/// 연결 창에 보여 줄 권장값 한 줄
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetLine {
    pub label: String,
    pub values: SamplingValues,
}

/// 연결 창에 보여 줄 권장값 묶음
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplingPreview {
    /// 계열 이름. 모르는 계열이면 `None`(권장값 = 서버 기본값).
    pub family: Option<String>,
    pub lines: Vec<PresetLine>,
}

pub fn preview(key: &str, display_name: &str) -> SamplingPreview {
    let Some(fam) = family(key, display_name) else {
        return SamplingPreview { family: None, lines: Vec::new() };
    };
    let on = ["off".to_string(), "on".to_string()];
    let mut lines = Vec::new();
    let mut push = |label: &str, v: Option<SamplingValues>| {
        if let Some(values) = v {
            if !lines.iter().any(|l: &PresetLine| l.values == values) {
                lines.push(PresetLine { label: label.to_string(), values });
            }
        }
    };
    match fam {
        Family::Qwen35 | Family::Qwen3 => {
            push("생각 켬 · 채팅", recommended(key, display_name, &on, Some("on"), false));
            push("생각 켬 · 프로젝트·코딩", recommended(key, display_name, &on, Some("on"), true));
            push("생각 끔", recommended(key, display_name, &on, Some("off"), false));
        }
        _ => push("모든 화면", recommended(key, display_name, &[], None, false)),
    }
    SamplingPreview { family: Some(fam.label().to_string()), lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Vec<String> {
        vec!["off".into(), "on".into()]
    }

    #[test]
    fn finds_families_from_keys_and_display_names() {
        assert_eq!(family("qwen3.5-9b", ""), Some(Family::Qwen35));
        assert_eq!(family("qwen/qwen3.6-35b-a3b", ""), Some(Family::Qwen35));
        assert_eq!(family("qwen3.5:9b", ""), Some(Family::Qwen35));
        assert_eq!(family("local-model", "Qwen3.5 9B"), Some(Family::Qwen35));
        assert_eq!(family("qwen3:8b", ""), Some(Family::Qwen3));
        assert_eq!(family("Qwen3-Coder-30B-A3B-Instruct", ""), Some(Family::Qwen3));
        assert_eq!(family("google/gemma-3-12b", ""), Some(Family::Gemma));
        assert_eq!(family("openai/gpt-oss-20b", ""), Some(Family::GptOss));
        assert_eq!(family("gpt_oss_20b", ""), Some(Family::GptOss));
        assert_eq!(family("meta-llama-3.1-8b-instruct", ""), Some(Family::Llama));
        assert_eq!(family("mistral-small-3.2-24b", ""), Some(Family::MistralSmall));
        assert_eq!(family("deepseek-r1-distill-qwen-7b", ""), Some(Family::DeepseekR1));
        assert_eq!(family("phi-4", ""), None);
        assert_eq!(family("plain-model", ""), None);
    }

    #[test]
    fn qwen35_follows_thinking_and_screen() {
        let o = opts();
        let chat = recommended("qwen3.5-9b", "", &o, None, false).unwrap();
        assert_eq!((chat.temperature, chat.top_p, chat.top_k, chat.min_p), (Some(1.0), Some(0.95), Some(20), Some(0.0)));
        let task = recommended("qwen3.5-9b", "", &o, Some("on"), true).unwrap();
        assert_eq!((task.temperature, task.top_p), (Some(0.6), Some(0.95)));
        let off = recommended("qwen3.5-9b", "", &o, Some("off"), true).unwrap();
        assert_eq!((off.temperature, off.top_p, off.top_k), (Some(0.7), Some(0.8), Some(20)));
    }

    #[test]
    fn qwen_without_reasoning_options_guesses_from_the_name() {
        // OpenAI 호환 서버는 추론 선택지를 모른다: 생각 모델은 생각한다고 보고, 끄기 설정은 쓸 수 없으니 무시한다.
        let v = recommended("qwen3.5-9b", "", &[], Some("off"), false).unwrap();
        assert_eq!(v.temperature, Some(1.0));
        let coder = recommended("qwen3-coder-30b-a3b-instruct", "", &[], None, true).unwrap();
        assert_eq!((coder.temperature, coder.top_p), (Some(0.7), Some(0.8)));
        let qwen3 = recommended("qwen3:8b", "", &opts(), None, false).unwrap();
        assert_eq!((qwen3.temperature, qwen3.top_p), (Some(0.6), Some(0.95)));
    }

    #[test]
    fn other_families_and_unknown_models() {
        let g = recommended("gemma-3-12b", "", &[], None, false).unwrap();
        assert_eq!((g.temperature, g.top_k), (Some(1.0), Some(64)));
        let oss = recommended("gpt-oss-20b", "", &[], None, true).unwrap();
        assert_eq!((oss.temperature, oss.top_p, oss.top_k), (Some(1.0), Some(1.0), None));
        assert_eq!(recommended("phi-4", "", &[], None, false), None);
    }

    #[test]
    fn model_pref_chooses_server_custom_or_auto() {
        let o = opts();
        let server = ModelPref { sampling: Some("server".into()), ..Default::default() };
        assert_eq!(for_request(Some(&server), "qwen3.5-9b", "", &o, None, false), None);
        let custom = ModelPref {
            sampling: Some("custom".into()),
            custom_sampling: Some(SamplingValues { temperature: Some(0.3), top_p: Some(7.0), top_k: None, min_p: Some(0.05) }),
            ..Default::default()
        };
        let v = for_request(Some(&custom), "qwen3.5-9b", "", &o, None, false).unwrap();
        assert_eq!(v, SamplingValues { temperature: Some(0.3), top_p: None, top_k: None, min_p: Some(0.05) }, "범위 밖 top_p는 버린다");
        let empty_custom = ModelPref { sampling: Some("custom".into()), ..Default::default() };
        assert_eq!(for_request(Some(&empty_custom), "qwen3.5-9b", "", &o, None, false), None);
        assert_eq!(for_request(None, "qwen3.5-9b", "", &o, None, false).unwrap().temperature, Some(1.0));
        let auto = ModelPref { sampling: Some("auto".into()), ..Default::default() };
        assert_eq!(for_request(Some(&auto), "phi-4", "", &o, None, false), None);
    }

    #[test]
    fn applies_only_set_fields() {
        let mut body = json!({"model": "m"});
        SamplingValues { temperature: Some(0.7), top_p: None, top_k: Some(20), min_p: None }.apply(&mut body);
        assert_eq!(body["temperature"], 0.7);
        assert_eq!(body["top_k"], 20);
        assert!(body.get("top_p").is_none() && body.get("min_p").is_none());
    }

    #[test]
    fn preview_lists_distinct_lines() {
        let q = preview("qwen3.5-9b", "");
        assert_eq!(q.family.as_deref(), Some("Qwen3.5 / Qwen3.6"));
        assert_eq!(q.lines.len(), 3);
        let g = preview("gemma-3-12b", "");
        assert_eq!(g.lines.len(), 1);
        assert!(preview("phi-4", "").family.is_none());
    }

    #[test]
    fn model_pref_round_trips_through_json() {
        let p: ModelPref = serde_json::from_str(r#"{"contextLength":16384,"sampling":"custom","customSampling":{"temperature":0.5,"topK":40}}"#).unwrap();
        assert_eq!(p.sampling.as_deref(), Some("custom"));
        assert_eq!(p.custom_sampling.unwrap().top_k, Some(40));
        let old: ModelPref = serde_json::from_str(r#"{"contextLength":16384}"#).unwrap();
        assert!(old.sampling.is_none() && old.custom_sampling.is_none(), "예전 설정 파일도 읽는다");
    }
}
