//! Decode `NextWordRequest` → `Intent`, apply against `Engine`, encode the
//! `NextWordResponse`. Generation-mismatch envelope reset lives one layer
//! up in `EngineHandle::handle`.

use crate::api::{Engine, Handled, Intent, NextWordError};
use protos::engine::{
    next_word_request, next_word_response, AppConfig, DecisionInput, NextWordRequest,
    NextWordResponse,
};

/// Decode the proto request method into a typed `Intent`. Returns
/// `MissingMethod` when `oneof method` is empty, `MissingDecisionInput`
/// when an intent's nested `DecisionInput` is missing.
fn decode_intent(req: &NextWordRequest) -> Result<DecodedRequest, NextWordError> {
    use next_word_request::Method;
    let method = req.method.clone().ok_or(NextWordError::MissingMethod)?;
    Ok(match method {
        Method::WordSelected(m) => {
            let now_ms = decision_input(m.input)?.now_ms;
            DecodedRequest::Decide(Intent::WordSelected {
                text: m.text,
                roman: m.roman,
                require_roman_mode: m.require_roman_mode,
                trigger_prediction: m.trigger_prediction,
                now_ms,
                preceding: m.preceding,
                learning_paused: m.learning_paused,
            })
        }
        Method::Backspace(m) => {
            let now_ms = decision_input(m.input)?.now_ms;
            DecodedRequest::Decide(Intent::Backspace {
                last_char: m.last_char,
                now_ms,
            })
        }
        // These three carry a `DecisionInput` on the wire but decide without
        // the time; the input stays required so the wire contract is unchanged.
        Method::ContextTimeoutFired(m) => {
            decision_input(m.input)?;
            DecodedRequest::Decide(Intent::ContextTimeoutFired)
        }
        Method::ClearForNewComposing(m) => {
            decision_input(m.input)?;
            DecodedRequest::Decide(Intent::ClearForNewComposing)
        }
        Method::ResetAll(m) => {
            decision_input(m.input)?;
            DecodedRequest::Decide(Intent::ResetAll)
        }
        Method::SetPredictionsVisible(m) => {
            DecodedRequest::Decide(Intent::SetPredictionsVisible { visible: m.visible })
        }
        Method::FilterPredictions(m) => DecodedRequest::Filter {
            raw: m.raw,
            query_generation: m.query_generation,
            now_ms: m.now_ms,
            limit: m.limit,
        },
        Method::PredictNext(_) => return Err(NextWordError::UnexpandedPredictNext),
    })
}

/// An intent's required `DecisionInput`.
fn decision_input(input: Option<DecisionInput>) -> Result<DecisionInput, NextWordError> {
    input.ok_or(NextWordError::MissingDecisionInput)
}

enum DecodedRequest {
    Decide(Intent),
    Filter {
        raw: Vec<protos::engine::RawNextWordPrediction>,
        query_generation: u64,
        now_ms: i64,
        limit: i32,
    },
}

/// Pure dispatch entry: decode the proto request and route to the matching
/// engine method (decide intents or the post-query filter).
pub fn handle(
    req: &NextWordRequest,
    engine: &mut Engine,
    config: &AppConfig,
) -> Result<Handled, NextWordError> {
    let decoded = decode_intent(req)?;
    let (result, associations) = match decoded {
        DecodedRequest::Decide(intent) => {
            let decided = engine.apply(intent, config);
            (
                next_word_response::Result::Decide(decided.result),
                decided.associations,
            )
        }
        DecodedRequest::Filter {
            raw,
            query_generation,
            now_ms,
            limit,
        } => {
            let filter = engine.filter(raw, query_generation, now_ms, limit, config)?;
            (next_word_response::Result::Filter(filter), Vec::new())
        }
    };
    Ok(Handled {
        response: NextWordResponse {
            result: Some(result),
        },
        associations,
    })
}
