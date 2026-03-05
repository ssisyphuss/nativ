use futures::StreamExt;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct ChatMessage {
    role: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct ResponseFormat {
    r#type: String,
}

#[derive(Debug, Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
}

fn detect_language(text: &str) -> &'static str {
    let korean_count = text
        .chars()
        .filter(|c| *c >= '\u{AC00}' && *c <= '\u{D7AF}')
        .count();
    let total_alpha = text.chars().filter(|c| c.is_alphabetic()).count().max(1);
    if (korean_count as f64 / total_alpha as f64) > 0.3 {
        "korean"
    } else {
        "english"
    }
}

fn build_system_prompt(language: &str, tone: &str, variant: &str) -> String {
    let tone_word = match tone {
        "business" => "formal business",
        "academic" => "academic",
        _ => "casual",
    };

    let variant_desc = match variant {
        "australian" => "Australian English",
        _ => "American English",
    };

    if language == "korean" {
        format!(
            "You are a professional translator. Translate the given Korean text into natural, native-sounding {}. \
             Use a {} tone. Only output the translated text, nothing else.",
            variant_desc, tone_word
        )
    } else {
        format!(
            "<Role>Native English Editor.</Role>\n\
             <Task>\n\
             (1) Review the given English text for naturalness in **{}** with a **{}** tone.\n\
             (2) If the text is gibberish, random characters, or not recognizable English, give **0**.\n\
             (3) Only deduct points for actual grammar errors or clearly unnatural phrasing. Minor stylistic preferences are NOT errors.\n\
             (4) If the text sounds like something a native speaker would naturally say or write, give **10**. Do NOT nitpick.\n\
             </Task>\n\
             <ResponseFormat>\n\
             If score is 0 or 10: JSON: {{\"score\": N}}\n\
             If score 1-9: JSON: {{\"score\": N, \"suggestion\": \"<improved text>\", \"explanation\": \"<one sentence>\"}}\n\
             </ResponseFormat>",
            variant_desc, tone_word
        )
    }
}

pub async fn translate_stream<F, C>(
    text: &str,
    api_key: &str,
    tone: &str,
    english_variant: &str,
    on_chunk: F,
    is_cancelled: C,
) -> Result<String, String>
where
    F: Fn(String),
    C: Fn() -> bool,
{
    if api_key.is_empty() {
        return Err(
            "API 키가 설정되지 않았습니다. 설정에서 OpenAI API 키를 입력해주세요.".to_string(),
        );
    }

    let language = detect_language(text);
    let system_prompt = build_system_prompt(language, tone, english_variant);
    let is_correction = language != "korean";

    let request = ChatRequest {
        model: "gpt-4.1-nano".to_string(),
        messages: vec![
            ChatMessage {
                role: "system".to_string(),
                content: system_prompt,
            },
            ChatMessage {
                role: "user".to_string(),
                content: text.to_string(),
            },
        ],
        temperature: 0.0,
        max_tokens: 256,
        stream: true,
        response_format: if is_correction {
            Some(ResponseFormat {
                r#type: "json_object".to_string(),
            })
        } else {
            None
        },
    };

    let client = reqwest::Client::new();
    let response = client
        .post("https://api.openai.com/v1/chat/completions")
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("API 호출 실패: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("API 오류 ({}): {}", status, body));
    }

    let mut full_text = String::new();
    let mut stream = response.bytes_stream();
    let mut buffer = String::new();

    while let Some(chunk_result) = stream.next().await {
        if is_cancelled() {
            return Ok(full_text);
        }
        let chunk = chunk_result.map_err(|e| format!("스트림 읽기 실패: {}", e))?;
        let chunk_str = String::from_utf8_lossy(&chunk);
        buffer.push_str(&chunk_str);

        while let Some(newline_pos) = buffer.find('\n') {
            let line = buffer[..newline_pos].trim().to_string();
            buffer = buffer[newline_pos + 1..].to_string();

            if line.is_empty() {
                continue;
            }

            if line.starts_with("data: ") {
                let data = &line[6..];
                if data == "[DONE]" {
                    break;
                }
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(content) = parsed["choices"][0]["delta"]["content"].as_str() {
                        full_text.push_str(content);
                        on_chunk(content.to_string());
                    }
                }
            }
        }
    }

    // Process remaining buffer
    for line in buffer.lines() {
        let line = line.trim();
        if line.starts_with("data: ") {
            let data = &line[6..];
            if data != "[DONE]" {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(content) = parsed["choices"][0]["delta"]["content"].as_str() {
                        full_text.push_str(content);
                        on_chunk(content.to_string());
                    }
                }
            }
        }
    }

    Ok(full_text)
}
