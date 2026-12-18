use crate::*;
pub fn exact(bytes: &[u8]) -> Res<V> {
    // Value alone would silently accept duplicate keys. Walk all nested maps as well.
    use serde::{
        Deserialize, Deserializer,
        de::{Error, MapAccess, SeqAccess, Visitor},
    };
    struct Check;
    impl<'de> Deserialize<'de> for Check {
        fn deserialize<T: Deserializer<'de>>(de: T) -> Result<Self, T::Error> {
            de.deserialize_any(Check)
        }
    }
    impl<'de> Visitor<'de> for Check {
        type Value = Check;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("exact JSON")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut m: M) -> Result<Check, M::Error> {
            let mut set = std::collections::HashSet::new();
            while let Some(k) = m.next_key::<String>()? {
                if !set.insert(k) {
                    return Err(M::Error::custom("duplicate"));
                }
                m.next_value::<Check>()?;
            }
            Ok(Check)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Check, A::Error> {
            while seq.next_element::<Check>()?.is_some() {}
            Ok(Check)
        }
        fn visit_str<E>(self, _: &str) -> Result<Check, E> {
            Ok(Check)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Check, E> {
            Ok(Check)
        }
        fn visit_bool<E>(self, _: bool) -> Result<Check, E> {
            Ok(Check)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Check, E> {
            Ok(Check)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Check, E> {
            Ok(Check)
        }
        fn visit_unit<E>(self) -> Result<Check, E> {
            Ok(Check)
        }
    }
    serde_json::from_slice::<Check>(bytes).map_err(|_| "JSON")?;
    serde_json::from_slice(bytes).map_err(|_| "JSON")
}
