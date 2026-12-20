//! Action Message Format 0, the encoding of RTMP commands (Adobe «AMF 0 File Format
//! Specification», 2006). Only the types RTMP servers send in answers are read; anything else
//! ends the reading of that message.

/// One AMF 0 value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// IEEE 754 double.
    Number(f64),
    /// True or false.
    Boolean(bool),
    /// UTF-8 text, short or long.
    String(String),
    /// Named properties in their order.
    Object(Vec<(String, Value)>),
    /// No value.
    Null,
    /// Not set.
    Undefined,
}

impl Value {
    /// A short text value.
    #[must_use]
    pub fn text(value: &str) -> Self {
        Self::String(value.to_owned())
    }

    /// The text, if this is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// The number, if this is one.
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    /// A property of an object.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Self::Object(properties) => properties
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }
}

const NUMBER: u8 = 0x00;
const BOOLEAN: u8 = 0x01;
const STRING: u8 = 0x02;
const OBJECT: u8 = 0x03;
const NULL: u8 = 0x05;
const UNDEFINED: u8 = 0x06;
const ECMA_ARRAY: u8 = 0x08;
const OBJECT_END: u8 = 0x09;
const STRICT_ARRAY: u8 = 0x0a;
const LONG_STRING: u8 = 0x0c;

/// Appends a value.
pub fn write(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Number(number) => {
            out.push(NUMBER);
            out.extend_from_slice(&number.to_be_bytes());
        }
        Value::Boolean(flag) => out.extend_from_slice(&[BOOLEAN, u8::from(*flag)]),
        Value::String(text) => match u16::try_from(text.len()) {
            Ok(length) => {
                out.push(STRING);
                out.extend_from_slice(&length.to_be_bytes());
                out.extend_from_slice(text.as_bytes());
            }
            Err(_) => {
                out.push(LONG_STRING);
                let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
                out.extend_from_slice(&length.to_be_bytes());
                out.extend_from_slice(&text.as_bytes()[..length as usize]);
            }
        },
        Value::Object(properties) => {
            out.push(OBJECT);
            for (key, value) in properties {
                write_key(out, key);
                write(out, value);
            }
            out.extend_from_slice(&[0, 0, OBJECT_END]);
        }
        Value::Null => out.push(NULL),
        Value::Undefined => out.push(UNDEFINED),
    }
}

fn write_key(out: &mut Vec<u8>, key: &str) {
    // Property names here are fixed short words.
    let length = u16::try_from(key.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&key.as_bytes()[..usize::from(length)]);
}

/// Reads values until the data ends or an unknown type comes.
#[must_use]
pub fn read_all(data: &[u8]) -> Vec<Value> {
    let mut reader = Reader { data, at: 0 };
    let mut values = Vec::new();
    while reader.at < data.len() {
        match reader.value(0) {
            Some(value) => values.push(value),
            None => break,
        }
    }
    values
}

/// Nesting deeper than this is refused, so a hostile server cannot exhaust the stack.
const MAX_DEPTH: usize = 16;

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let end = self.at.checked_add(count)?;
        let bytes = self.data.get(self.at..end)?;
        self.at = end;
        Some(bytes)
    }

    fn u16(&mut self) -> Option<usize> {
        let bytes = self.take(2)?;
        Some(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
    }

    fn u32(&mut self) -> Option<usize> {
        let bytes = self.take(4)?;
        usize::try_from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])).ok()
    }

    fn text(&mut self, length: usize) -> Option<String> {
        Some(String::from_utf8_lossy(self.take(length)?).into_owned())
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        let kind = *self.take(1)?.first()?;
        match kind {
            NUMBER => {
                let bytes: [u8; 8] = self.take(8)?.try_into().ok()?;
                Some(Value::Number(f64::from_be_bytes(bytes)))
            }
            BOOLEAN => Some(Value::Boolean(*self.take(1)?.first()? != 0)),
            STRING => {
                let length = self.u16()?;
                self.text(length).map(Value::String)
            }
            LONG_STRING => {
                let length = self.u32()?;
                self.text(length).map(Value::String)
            }
            OBJECT => self.properties(depth).map(Value::Object),
            ECMA_ARRAY => {
                // The count is only a hint; the end marker closes the array.
                self.take(4)?;
                self.properties(depth).map(Value::Object)
            }
            STRICT_ARRAY => {
                let count = self.u32()?;
                let mut items = Vec::new();
                for index in 0..count {
                    items.push((index.to_string(), self.value(depth + 1)?));
                }
                Some(Value::Object(items))
            }
            NULL => Some(Value::Null),
            UNDEFINED => Some(Value::Undefined),
            _ => None,
        }
    }

    fn properties(&mut self, depth: usize) -> Option<Vec<(String, Value)>> {
        let mut properties = Vec::new();
        loop {
            let length = self.u16()?;
            if length == 0 {
                let end = *self.take(1)?.first()?;
                return (end == OBJECT_END).then_some(properties);
            }
            let key = self.text(length)?;
            let value = self.value(depth + 1)?;
            properties.push((key, value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_as_written() {
        let values = vec![
            Value::text("connect"),
            Value::Number(1.0),
            Value::Object(vec![
                ("app".into(), Value::text("live2")),
                ("fpad".into(), Value::Boolean(false)),
                (
                    "nested".into(),
                    Value::Object(vec![("x".into(), Value::Null)]),
                ),
            ]),
            Value::Null,
            Value::Undefined,
            Value::String("ґ".repeat(40_000)),
        ];
        let mut out = Vec::new();
        for value in &values {
            write(&mut out, value);
        }
        assert_eq!(read_all(&out), values);
    }

    #[test]
    fn known_bytes_of_a_command_are_exact() {
        let mut out = Vec::new();
        write(&mut out, &Value::text("_result"));
        write(&mut out, &Value::Number(1.0));
        assert_eq!(
            out,
            [
                0x02, 0, 7, b'_', b'r', b'e', b's', b'u', b'l', b't', 0x00, 0x3f, 0xf0, 0, 0, 0, 0,
                0, 0
            ]
        );
    }

    #[test]
    fn arrays_are_read_as_objects() {
        // ECMA array with one property, then a strict array of two numbers.
        let mut data = vec![ECMA_ARRAY, 0, 0, 0, 1, 0, 1, b'a'];
        write(&mut data, &Value::Number(2.0));
        data.extend_from_slice(&[0, 0, OBJECT_END, STRICT_ARRAY, 0, 0, 0, 2]);
        write(&mut data, &Value::Number(3.0));
        write(&mut data, &Value::Boolean(true));
        let values = read_all(&data);
        assert_eq!(values[0].get("a"), Some(&Value::Number(2.0)));
        assert_eq!(values[1].get("1"), Some(&Value::Boolean(true)));
    }

    #[test]
    fn broken_or_hostile_data_stops_the_reading_without_panic() {
        assert!(read_all(&[STRING, 0, 200, b'a']).is_empty());
        assert!(read_all(&[0x42]).is_empty());
        // Objects nested far too deep.
        let mut deep = Vec::new();
        for _ in 0..100 {
            deep.extend_from_slice(&[OBJECT, 0, 1, b'k']);
        }
        assert!(read_all(&deep).is_empty());
        // Values before the broken part are kept.
        let mut data = Vec::new();
        write(&mut data, &Value::text("onStatus"));
        data.push(NUMBER);
        assert_eq!(read_all(&data), vec![Value::text("onStatus")]);
    }
}
