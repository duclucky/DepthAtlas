//! Recompute the published observations. Never call the hosted reader or network.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
const INPUT: &[u8] = include_bytes!("../decision.json.gz");
const DIGEST: &str = "e8ad46bfa3367104193f9bf05580e7de6b6703a679cf319fa3c693b825cc9f19";
// Derived from the last window of each original public export before this build.
const OBSERVATIONS: [(usize, &str); 3] = [
    (
        1,
        "da33f836d7513f69e7678f2b5169db70ee8afb7ad61c99b85712723b63e9b127",
    ),
    (
        6,
        "6d056aae99661c73d67976db6030d9806ea56916e334b000473c6002606bd423",
    ),
    (
        24,
        "ede93575eed65bf14e076bbcd015e6ced537795f87ebe77ade66097aa3b19994",
    ),
];

fn decode(bytes: &[u8]) -> Res<V> {
    if hex::encode(Sha256::digest(bytes)) != DIGEST {
        return Err("INPUT_DIGEST");
    }
    let mut b = vec![];
    flate2::read::GzDecoder::new(bytes)
        .take(2_000_000)
        .read_to_end(&mut b)
        .map_err(|_| "COMPRESSED_INPUT")?;
    wire::exact(&b)
}
pub fn verify() -> Res<V> {
    let data = decode(INPUT)?;
    let p = &data["params"];
    let policy = Policy::parse(p, false)?;
    let frames = arr(&data["frames"]);
    let last = frames.len() - 1;
    let at = data["at"].as_i64().ok_or("CLOCK")?;
    for f in frames.iter().filter(|f| !f.is_null()) {
        feed::validate(f, at)?;
    }
    let read = |slot: i64| {
        let pair = data["sources"][slot.to_string()].as_array()?;
        Some((pair.first()?.clone(), pair.get(1)?.clone()))
    };
    let mut cases = vec![];
    for (h, expected) in OBSERVATIONS {
        let mut w =
            route_replay::evaluate(&data, last - h, h, &policy, &read).ok_or("MISSING_EVIDENCE")?;
        let fingerprint = hash(&json!([
            w["entry_id"],
            w["exit_id"],
            w["entry"]["rows"],
            w["results"]["route"],
            w["results"]["buffered"]
        ]));
        if fingerprint != expected {
            return Err("OBSERVATION_MISMATCH");
        }
        w["verified_sha256"] = fingerprint.into();
        w["hours"] = h.into();
        cases.push(w);
    }
    let frame = &frames[last];
    let z = Decision::new(&data, last, &policy);
    let plan = z.preview(frame);
    let (book, ctx) = read(at / recorder::STEP * recorder::STEP).ok_or("CONTEXT")?;
    let review = venues::compare_at(
        frame,
        &plan,
        policy.args,
        policy.exit,
        true,
        &z,
        book,
        ctx,
        at,
    );
    let proposal =
        treasury_report::report(&plan, &review, &policy, network(&z), &data["volumes"][last]);
    let snapshot = json!({"frame":frame["proof"],"assets":KEYS.map(|k| json!({"pair_id":k,"base":frame["markets"][k]["base"],"quote":frame["markets"][k]["quote"]})),
        "alternatives":review["alternatives"],"ledger":review["bell"]["ledger"],"allocation":review["paths"]["allocation"],"proposal":proposal});
    Ok(seal(
        json!({"snapshot":snapshot,"source":"FROZEN_MAINNET","input_sha256":DIGEST,"network":"MAINNET","policy_id":POLICY,"params":p,"windows":cases,"execution_authorized":false}),
    ))
}

#[test]
fn changed_inputs_fail_closed() {
    let mut bad = INPUT.to_vec();
    bad[32] ^= 1;
    assert_eq!(decode(&bad), Err("INPUT_DIGEST"));
}
#[test]
fn reproduced_decisions_match_public_observations() {
    let v = verify().unwrap();
    assert_eq!(v["execution_authorized"], false);
    assert_eq!(
        v.to_string(),
        include_str!("../decision-result.json").trim()
    );
    assert_eq!(arr(&v["windows"]).len(), 3);
    assert_eq!(v["snapshot"]["proposal"]["decision"], "WITHHOLD");
    assert_eq!(v["snapshot"]["proposal"]["volume_gain_pp"], "0.0146985");
    assert_eq!(v["snapshot"]["alternatives"][2]["spent_usdc"], "0.0000000");
    assert_eq!(v["snapshot"]["alternatives"][3]["stress_pass"], 6);
    assert_eq!(v["windows"][2]["results"]["cushion"]["covered"], 8);
    assert_eq!(v["windows"][2]["challenge"]["distinct"], false);
    assert_eq!(v["windows"][2]["challenge"]["matched_spend"], true);
    assert_eq!(v["windows"][2]["challenge"]["native_only_exit"], 4);
    for (w, (route, buffered)) in arr(&v["windows"]).iter().zip([(8, 6), (8, 6), (6, 7)]) {
        assert_eq!(w["results"]["route"]["covered"], route);
        assert_eq!(w["results"]["buffered"]["covered"], buffered);
        assert_eq!(arr(&w["entry"]["rows"]).len(), 9);
        assert!(
            w["original_paths"]["passed"].as_u64().unwrap() >= w["same_best"].as_u64().unwrap()
        );
    }
}
