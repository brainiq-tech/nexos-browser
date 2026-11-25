//! GGUF model files (versions 2 and 3), parsed without copying from a byte
//! slice (ADR-0015 §1).
//!
//! A model file comes from the internet, so it is untrusted input. Every count,
//! length, offset and shape is checked against the file and against fixed
//! limits before use, all arithmetic is checked, and nothing here panics on any
//! input (fuzzed). Tensor data is never touched: the engine gets bounds-checked
//! slices.
//!
//! Layout: magic `GGUF`, version (u32), tensor count (u64), metadata count
//! (u64); the metadata (key string, value type, value); the tensor table (name,
//! dimension count, dimensions, type, offset); padding to `general.alignment`
//! (32 by default); then the tensor data.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use core::fmt;

/// Most tensors a file may declare.
pub const MAX_TENSORS: u64 = 65_536;
/// Most metadata entries.
pub const MAX_KVS: u64 = 65_536;
/// Longest string (key, value, tensor name, or one array element), in bytes.
pub const MAX_STRING: u64 = 1 << 20;
/// Most elements in one metadata array (a vocabulary is ~50k–250k).
pub const MAX_ARRAY: u64 = 1 << 22;
/// Most dimensions per tensor.
pub const MAX_DIMS: usize = 4;

/// Why a file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a GGUF file.
    BadMagic,
    /// A GGUF version other than 2 or 3.
    Version(u32),
    /// The file ends inside a structure.
    Truncated,
    /// A count or size above the fixed limits.
    TooLarge,
    /// A metadata value type that doesn't exist.
    BadValueType(u32),
    /// A key or tensor name that isn't UTF-8.
    BadString,
    /// `general.alignment` is not a power of two (or has the wrong type).
    BadAlignment,
    /// A tensor type code we don't know (so its size can't be checked).
    UnknownTensorType(u32),
    /// A tensor shape that is empty, overflows, or isn't a whole number of blocks.
    BadShape,
    /// A tensor whose data is misaligned, outside the file, or overlaps another.
    BadOffset,
    /// Two tensors or two keys with the same name.
    Duplicate,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadMagic => f.write_str("not a GGUF file"),
            Error::Version(v) => write!(f, "GGUF version {v} is not supported (2 and 3 are)"),
            Error::Truncated => f.write_str("the file is cut short"),
            Error::TooLarge => f.write_str("a count or size is beyond the limits"),
            Error::BadValueType(t) => write!(f, "unknown metadata value type {t}"),
            Error::BadString => f.write_str("a name is not valid UTF-8"),
            Error::BadAlignment => f.write_str("bad general.alignment"),
            Error::UnknownTensorType(t) => write!(f, "unknown tensor type {t}"),
            Error::BadShape => f.write_str("a tensor has an invalid shape"),
            Error::BadOffset => f.write_str("a tensor's data is misplaced"),
            Error::Duplicate => f.write_str("a name appears twice"),
        }
    }
}

/// Tensor element types (ggml type codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TensorType {
    /// 32-bit float.
    F32,
    /// 16-bit IEEE float.
    F16,
    /// bfloat16.
    Bf16,
    /// 32 weights per block: f16 scale + 16 bytes of 4-bit values (offset 8).
    Q4_0,
    /// 32 weights per block: f16 scale + 32 signed bytes.
    Q8_0,
    /// Any other known ggml type (code), parsed for its size but not computed with.
    Other(u32),
}

impl TensorType {
    /// The type for a ggml code, with (weights per block, bytes per block).
    #[must_use]
    pub fn from_code(code: u32) -> Option<(TensorType, u64, u64)> {
        let (ty, block, bytes) = match code {
            0 => (TensorType::F32, 1, 4),
            1 => (TensorType::F16, 1, 2),
            2 => (TensorType::Q4_0, 32, 18),
            3 => (TensorType::Other(3), 32, 20), // Q4_1
            6 => (TensorType::Other(6), 32, 22), // Q5_0
            7 => (TensorType::Other(7), 32, 24), // Q5_1
            8 => (TensorType::Q8_0, 32, 34),
            9 => (TensorType::Other(9), 32, 36),     // Q8_1
            10 => (TensorType::Other(10), 256, 84),  // Q2_K
            11 => (TensorType::Other(11), 256, 110), // Q3_K
            12 => (TensorType::Other(12), 256, 144), // Q4_K
            13 => (TensorType::Other(13), 256, 176), // Q5_K
            14 => (TensorType::Other(14), 256, 210), // Q6_K
            15 => (TensorType::Other(15), 256, 292), // Q8_K
            16 => (TensorType::Other(16), 256, 66),  // IQ2_XXS
            17 => (TensorType::Other(17), 256, 74),  // IQ2_XS
            18 => (TensorType::Other(18), 256, 98),  // IQ3_XXS
            19 => (TensorType::Other(19), 256, 50),  // IQ1_S
            20 => (TensorType::Other(20), 32, 18),   // IQ4_NL
            21 => (TensorType::Other(21), 256, 110), // IQ3_S
            22 => (TensorType::Other(22), 256, 82),  // IQ2_S
            23 => (TensorType::Other(23), 256, 136), // IQ4_XS
            24 => (TensorType::Other(24), 1, 1),     // I8
            25 => (TensorType::Other(25), 1, 2),     // I16
            26 => (TensorType::Other(26), 1, 4),     // I32
            27 => (TensorType::Other(27), 1, 8),     // I64
            28 => (TensorType::Other(28), 1, 8),     // F64
            29 => (TensorType::Other(29), 256, 56),  // IQ1_M
            30 => (TensorType::Bf16, 1, 2),
            _ => return None,
        };
        Some((ty, block, bytes))
    }

    /// A short name for messages.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            TensorType::F32 => "F32",
            TensorType::F16 => "F16",
            TensorType::Bf16 => "BF16",
            TensorType::Q4_0 => "Q4_0",
            TensorType::Q8_0 => "Q8_0",
            TensorType::Other(3) => "Q4_1",
            TensorType::Other(6) => "Q5_0",
            TensorType::Other(7) => "Q5_1",
            TensorType::Other(12) => "Q4_K",
            TensorType::Other(13) => "Q5_K",
            TensorType::Other(14) => "Q6_K",
            TensorType::Other(c) if (10..=11).contains(&c) => "K-quant",
            TensorType::Other(_) => "another quantisation",
        }
    }
}

/// Metadata value types.
mod vt {
    pub const U8: u32 = 0;
    pub const I8: u32 = 1;
    pub const U16: u32 = 2;
    pub const I16: u32 = 3;
    pub const U32: u32 = 4;
    pub const I32: u32 = 5;
    pub const F32: u32 = 6;
    pub const BOOL: u32 = 7;
    pub const STRING: u32 = 8;
    pub const ARRAY: u32 = 9;
    pub const U64: u32 = 10;
    pub const I64: u32 = 11;
    pub const F64: u32 = 12;
}

/// A metadata value. Strings are raw bytes (usually UTF-8); arrays are read on
/// demand through [`Array`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    /// Any unsigned integer type.
    Uint(u64),
    /// Any signed integer type.
    Int(i64),
    /// f32 or f64.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A string's bytes.
    Str(&'a [u8]),
    /// An array (validated at parse time).
    Array(Array<'a>),
}

impl<'a> Value<'a> {
    /// The value as an unsigned integer, if it is a non-negative integer.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Uint(v) => Some(v),
            Value::Int(v) => u64::try_from(v).ok(),
            _ => None,
        }
    }

    /// The value as a float, if it is a number.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Float(v) => Some(v),
            Value::Uint(v) => Some(v as f64),
            Value::Int(v) => Some(v as f64),
            _ => None,
        }
    }

    /// The value as UTF-8 text.
    #[must_use]
    pub fn as_str(&self) -> Option<&'a str> {
        match *self {
            Value::Str(b) => core::str::from_utf8(b).ok(),
            _ => None,
        }
    }
}

/// A metadata array, validated when the file was parsed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Array<'a> {
    elem: u32,
    len: u64,
    bytes: &'a [u8],
}

impl<'a> Array<'a> {
    /// Element count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether the array is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The elements, in order. Nested arrays are yielded as [`Value::Array`].
    #[must_use]
    pub fn iter(&self) -> ArrayIter<'a> {
        ArrayIter {
            r: Reader {
                b: self.bytes,
                at: 0,
            },
            elem: self.elem,
            left: self.len,
        }
    }

    /// Whether the elements are strings.
    #[must_use]
    pub fn is_strings(&self) -> bool {
        self.elem == vt::STRING
    }
}

/// Iterator over an [`Array`].
#[derive(Debug, Clone)]
pub struct ArrayIter<'a> {
    r: Reader<'a>,
    elem: u32,
    left: u64,
}

impl<'a> Iterator for ArrayIter<'a> {
    type Item = Value<'a>;
    fn next(&mut self) -> Option<Value<'a>> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        // Validated at parse time, so this can't fail; stop quietly if it does.
        let v = self.r.value(self.elem, 1).ok();
        if v.is_none() {
            self.left = 0;
        }
        v
    }
}

/// One tensor's description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tensor<'a> {
    /// Its name (such as `blk.0.attn_q.weight`).
    pub name: &'a str,
    /// Dimensions, innermost first (ggml order); unused ones are 1.
    pub dims: [u64; MAX_DIMS],
    /// How many of `dims` the file gave.
    pub n_dims: usize,
    /// Element type.
    pub ty: TensorType,
    /// Where its data starts in the file.
    pub offset: usize,
    /// Its data length in bytes.
    pub size: usize,
}

impl Tensor<'_> {
    /// Element count.
    #[must_use]
    pub fn elements(&self) -> u64 {
        self.dims.iter().product()
    }
}

/// A parsed file: metadata and tensor table over the original bytes.
#[derive(Debug)]
pub struct Gguf<'a> {
    bytes: &'a [u8],
    /// Format version (2 or 3).
    pub version: u32,
    kvs: Vec<(&'a str, Value<'a>)>,
    tensors: Vec<Tensor<'a>>,
    /// Data alignment.
    pub alignment: usize,
}

#[derive(Debug, Clone)]
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: u64) -> Result<&'a [u8], Error> {
        let n = usize::try_from(n).map_err(|_| Error::Truncated)?;
        let end = self.at.checked_add(n).ok_or(Error::Truncated)?;
        let s = self.b.get(self.at..end).ok_or(Error::Truncated)?;
        self.at = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn u64(&mut self) -> Result<u64, Error> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(u64::from_le_bytes(a))
    }
    fn string(&mut self) -> Result<&'a [u8], Error> {
        let n = self.u64()?;
        if n > MAX_STRING {
            return Err(Error::TooLarge);
        }
        self.take(n)
    }
    fn name(&mut self) -> Result<&'a str, Error> {
        core::str::from_utf8(self.string()?).map_err(|_| Error::BadString)
    }

    /// Reads one value of type `ty`. `depth` bounds nested arrays.
    fn value(&mut self, ty: u32, depth: u32) -> Result<Value<'a>, Error> {
        let b = |s: &[u8]| s[0];
        Ok(match ty {
            vt::U8 => Value::Uint(u64::from(b(self.take(1)?))),
            vt::I8 => Value::Int(i64::from(b(self.take(1)?) as i8)),
            vt::U16 => {
                let s = self.take(2)?;
                Value::Uint(u64::from(u16::from_le_bytes([s[0], s[1]])))
            }
            vt::I16 => {
                let s = self.take(2)?;
                Value::Int(i64::from(i16::from_le_bytes([s[0], s[1]])))
            }
            vt::U32 => Value::Uint(u64::from(self.u32()?)),
            vt::I32 => Value::Int(i64::from(self.u32()? as i32)),
            vt::F32 => Value::Float(f64::from(f32::from_bits(self.u32()?))),
            vt::BOOL => match b(self.take(1)?) {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return Err(Error::BadValueType(vt::BOOL)),
            },
            vt::STRING => Value::Str(self.string()?),
            vt::U64 => Value::Uint(self.u64()?),
            vt::I64 => Value::Int(self.u64()? as i64),
            vt::F64 => Value::Float(f64::from_bits(self.u64()?)),
            vt::ARRAY => {
                if depth > 3 {
                    return Err(Error::TooLarge);
                }
                let elem = self.u32()?;
                let len = self.u64()?;
                if len > MAX_ARRAY {
                    return Err(Error::TooLarge);
                }
                let start = self.at;
                for _ in 0..len {
                    self.value(elem, depth + 1)?;
                }
                Value::Array(Array {
                    elem,
                    len,
                    bytes: &self.b[start..self.at],
                })
            }
            t => return Err(Error::BadValueType(t)),
        })
    }
}

impl<'a> Gguf<'a> {
    /// Parses and validates `bytes` (the whole file).
    pub fn parse(bytes: &'a [u8]) -> Result<Gguf<'a>, Error> {
        let mut r = Reader { b: bytes, at: 0 };
        if r.take(4).map_err(|_| Error::BadMagic)? != b"GGUF" {
            return Err(Error::BadMagic);
        }
        let version = r.u32()?;
        if version != 2 && version != 3 {
            return Err(Error::Version(version));
        }
        let n_tensors = r.u64()?;
        let n_kvs = r.u64()?;
        if n_tensors > MAX_TENSORS || n_kvs > MAX_KVS {
            return Err(Error::TooLarge);
        }
        let mut kvs: Vec<(&str, Value<'_>)> = Vec::new();
        kvs.try_reserve(n_kvs as usize)
            .map_err(|_| Error::TooLarge)?;
        for _ in 0..n_kvs {
            let key = r.name()?;
            let ty = r.u32()?;
            let v = r.value(ty, 0)?;
            if kvs.iter().any(|(k, _)| *k == key) {
                return Err(Error::Duplicate);
            }
            kvs.push((key, v));
        }
        let alignment = match kvs.iter().find(|(k, _)| *k == "general.alignment") {
            None => 32,
            Some((_, Value::Uint(a))) if a.is_power_of_two() && *a <= 1 << 16 => *a as usize,
            Some(_) => return Err(Error::BadAlignment),
        };

        struct Raw<'a> {
            name: &'a str,
            dims: [u64; MAX_DIMS],
            n_dims: usize,
            ty: TensorType,
            rel: u64,
            size: u64,
        }
        let mut raw: Vec<Raw<'_>> = Vec::new();
        raw.try_reserve(n_tensors as usize)
            .map_err(|_| Error::TooLarge)?;
        for _ in 0..n_tensors {
            let name = r.name()?;
            let n_dims = r.u32()? as usize;
            if n_dims == 0 || n_dims > MAX_DIMS {
                return Err(Error::BadShape);
            }
            let mut dims = [1u64; MAX_DIMS];
            for d in dims.iter_mut().take(n_dims) {
                *d = r.u64()?;
                if *d == 0 {
                    return Err(Error::BadShape);
                }
            }
            let code = r.u32()?;
            let (ty, block, block_bytes) =
                TensorType::from_code(code).ok_or(Error::UnknownTensorType(code))?;
            let rel = r.u64()?;
            let elements = dims
                .iter()
                .try_fold(1u64, |a, &d| a.checked_mul(d))
                .ok_or(Error::BadShape)?;
            if !dims[0].is_multiple_of(block) {
                return Err(Error::BadShape);
            }
            let size = (elements / block)
                .checked_mul(block_bytes)
                .ok_or(Error::BadShape)?;
            raw.push(Raw {
                name,
                dims,
                n_dims,
                ty,
                rel,
                size,
            });
        }
        let data_start =
            r.at.checked_next_multiple_of(alignment)
                .ok_or(Error::Truncated)?;
        if data_start > bytes.len() {
            return Err(Error::Truncated);
        }
        let data_len = (bytes.len() - data_start) as u64;
        let mut tensors = Vec::new();
        tensors
            .try_reserve(raw.len())
            .map_err(|_| Error::TooLarge)?;
        for t in &raw {
            if !t.rel.is_multiple_of(alignment as u64) {
                return Err(Error::BadOffset);
            }
            let end = t.rel.checked_add(t.size).ok_or(Error::BadOffset)?;
            if end > data_len {
                return Err(Error::BadOffset);
            }
            tensors.push(Tensor {
                name: t.name,
                dims: t.dims,
                n_dims: t.n_dims,
                ty: t.ty,
                offset: data_start + t.rel as usize,
                size: t.size as usize,
            });
        }
        // No two tensors may share bytes or a name.
        let mut order: Vec<usize> = (0..tensors.len()).collect();
        order.sort_unstable_by_key(|&i| tensors[i].offset);
        for w in order.windows(2) {
            let (a, b) = (&tensors[w[0]], &tensors[w[1]]);
            if a.offset + a.size > b.offset {
                return Err(Error::BadOffset);
            }
        }
        let mut names: Vec<&str> = tensors.iter().map(|t| t.name).collect();
        names.sort_unstable();
        if names.windows(2).any(|w| w[0] == w[1]) {
            return Err(Error::Duplicate);
        }
        Ok(Gguf {
            bytes,
            version,
            kvs,
            tensors,
            alignment,
        })
    }

    /// A metadata value.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Value<'a>> {
        self.kvs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    /// A metadata value as an unsigned integer.
    #[must_use]
    pub fn uint(&self, key: &str) -> Option<u64> {
        self.get(key)?.as_u64()
    }

    /// A metadata value as a float.
    #[must_use]
    pub fn float(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_f64()
    }

    /// A metadata value as text.
    #[must_use]
    pub fn str(&self, key: &str) -> Option<&'a str> {
        self.get(key)?.as_str()
    }

    /// A metadata array.
    #[must_use]
    pub fn array(&self, key: &str) -> Option<Array<'a>> {
        match self.get(key)? {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// All metadata, in file order.
    pub fn metadata(&self) -> impl Iterator<Item = (&'a str, Value<'a>)> + '_ {
        self.kvs.iter().copied()
    }

    /// All tensors, in file order.
    #[must_use]
    pub fn tensors(&self) -> &[Tensor<'a>] {
        &self.tensors
    }

    /// A tensor by name.
    #[must_use]
    pub fn tensor(&self, name: &str) -> Option<&Tensor<'a>> {
        self.tensors.iter().find(|t| t.name == name)
    }

    /// A tensor's data (checked at parse time to lie inside the file).
    #[must_use]
    pub fn data(&self, t: &Tensor<'_>) -> &'a [u8] {
        self.bytes.get(t.offset..t.offset + t.size).unwrap_or(&[])
    }
}

/// Builds GGUF files, for tests and tools.
pub mod build {
    use alloc::vec::Vec;

    /// A metadata value to write.
    #[derive(Debug, Clone)]
    pub enum V<'a> {
        /// u32.
        U32(u32),
        /// f32.
        F32(f32),
        /// A string.
        Str(&'a str),
        /// An array of strings.
        Strs(Vec<&'a str>),
        /// An array of f32.
        F32s(Vec<f32>),
        /// An array of i32.
        I32s(Vec<i32>),
    }

    fn string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u64).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    /// A version-3 file with `kvs` and `tensors` (name, dims, type code, data),
    /// aligned to 32.
    #[must_use]
    pub fn file(kvs: &[(&str, V<'_>)], tensors: &[(&str, &[u64], u32, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"GGUF");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
        out.extend_from_slice(&(kvs.len() as u64).to_le_bytes());
        for (k, v) in kvs {
            string(&mut out, k);
            match v {
                V::U32(x) => {
                    out.extend_from_slice(&4u32.to_le_bytes());
                    out.extend_from_slice(&x.to_le_bytes());
                }
                V::F32(x) => {
                    out.extend_from_slice(&6u32.to_le_bytes());
                    out.extend_from_slice(&x.to_le_bytes());
                }
                V::Str(s) => {
                    out.extend_from_slice(&8u32.to_le_bytes());
                    string(&mut out, s);
                }
                V::Strs(a) => {
                    out.extend_from_slice(&9u32.to_le_bytes());
                    out.extend_from_slice(&8u32.to_le_bytes());
                    out.extend_from_slice(&(a.len() as u64).to_le_bytes());
                    for s in a {
                        string(&mut out, s);
                    }
                }
                V::F32s(a) => {
                    out.extend_from_slice(&9u32.to_le_bytes());
                    out.extend_from_slice(&6u32.to_le_bytes());
                    out.extend_from_slice(&(a.len() as u64).to_le_bytes());
                    for x in a {
                        out.extend_from_slice(&x.to_le_bytes());
                    }
                }
                V::I32s(a) => {
                    out.extend_from_slice(&9u32.to_le_bytes());
                    out.extend_from_slice(&5u32.to_le_bytes());
                    out.extend_from_slice(&(a.len() as u64).to_le_bytes());
                    for x in a {
                        out.extend_from_slice(&x.to_le_bytes());
                    }
                }
            }
        }
        let mut rel = 0u64;
        let mut offsets = Vec::new();
        for (name, dims, ty, data) in tensors {
            string(&mut out, name);
            out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in *dims {
                out.extend_from_slice(&d.to_le_bytes());
            }
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&rel.to_le_bytes());
            offsets.push(rel);
            rel = (rel + data.len() as u64).next_multiple_of(32);
        }
        let start = out.len().next_multiple_of(32);
        out.resize(start, 0);
        for ((_, _, _, data), off) in tensors.iter().zip(offsets) {
            out.resize(start + off as usize, 0);
            out.extend_from_slice(data);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::build::{V, file};
    use super::*;
    use alloc::vec;

    fn sample() -> Vec<u8> {
        file(
            &[
                ("general.architecture", V::Str("llama")),
                ("llama.block_count", V::U32(2)),
                ("llama.rope.freq_base", V::F32(10000.0)),
                ("tokenizer.ggml.tokens", V::Strs(vec!["a", "b", "ab"])),
                ("tokenizer.ggml.scores", V::F32s(vec![0.0, -1.0, -2.0])),
            ],
            &[("w", &[2, 3], 0, &[0u8; 24]), ("q", &[32], 8, &[1u8; 34])],
        )
    }

    #[test]
    fn parses_metadata_and_tensors() {
        let bytes = sample();
        let g = Gguf::parse(&bytes).unwrap();
        assert_eq!(g.version, 3);
        assert_eq!(g.str("general.architecture"), Some("llama"));
        assert_eq!(g.uint("llama.block_count"), Some(2));
        assert_eq!(g.float("llama.rope.freq_base"), Some(10000.0));
        let toks: Vec<_> = g
            .array("tokenizer.ggml.tokens")
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(toks, ["a", "b", "ab"]);
        let w = g.tensor("w").unwrap();
        assert_eq!(
            (w.dims, w.n_dims, w.ty, w.size),
            ([2, 3, 1, 1], 2, TensorType::F32, 24)
        );
        let q = g.tensor("q").unwrap();
        assert_eq!((q.ty, q.size), (TensorType::Q8_0, 34));
        assert_eq!(g.data(q), &[1u8; 34]);
        assert_eq!(q.offset % 32, 0);
    }

    #[test]
    fn refuses_bad_files() {
        assert_eq!(Gguf::parse(b"GGML").unwrap_err(), Error::BadMagic);
        let mut b = sample();
        b[4] = 9;
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::Version(9));
        let b = sample();
        assert_eq!(
            Gguf::parse(&b[..b.len() - 1]).unwrap_err(),
            Error::BadOffset
        );
        assert_eq!(Gguf::parse(&b[..40]).unwrap_err(), Error::Truncated);
        // A Q8_0 tensor whose row isn't a whole number of 32-weight blocks.
        let b = file(&[], &[("q", &[31], 8, &[0u8; 34])]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::BadShape);
        // Overflowing shape.
        let b = file(&[], &[("w", &[u64::MAX, 4], 0, &[])]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::BadShape);
        // Unknown type.
        let b = file(&[], &[("w", &[4], 99, &[0u8; 16])]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::UnknownTensorType(99));
        // Duplicate names.
        let b = file(&[], &[("w", &[1], 0, &[0u8; 4]), ("w", &[1], 0, &[0u8; 4])]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::Duplicate);
        let b = file(&[("k", V::U32(1)), ("k", V::U32(2))], &[]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::Duplicate);
        // Bad alignment.
        let b = file(&[("general.alignment", V::U32(3))], &[]);
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::BadAlignment);
    }

    #[test]
    fn overlapping_tensors_are_refused() {
        let mut b = file(
            &[],
            &[("a", &[8], 0, &[0u8; 32]), ("b", &[8], 0, &[0u8; 32])],
        );
        // Point b's offset (the last 8 bytes of the tensor table) at a's data.
        let table_end = b.len() - 64;
        let pos = (0..table_end - 8)
            .rev()
            .find(|&i| b[i..i + 8] == 32u64.to_le_bytes())
            .unwrap();
        b[pos..pos + 8].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::BadOffset);
    }

    #[test]
    fn huge_counts_are_refused_without_allocating() {
        let mut b = Vec::new();
        b.extend_from_slice(b"GGUF");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&u64::MAX.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::TooLarge);
        let mut b = file(&[("k", V::U32(1))], &[]);
        // Make the key length enormous.
        b[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(Gguf::parse(&b).unwrap_err(), Error::TooLarge);
    }

    proptest::proptest! {
        #[test]
        fn never_panics_on_mutations(edits in proptest::collection::vec((0usize..400, proptest::prelude::any::<u8>()), 1..8)) {
            let mut b = sample();
            for (i, v) in edits {
                let n = b.len();
                b[i % n] = v;
            }
            if let Ok(g) = Gguf::parse(&b) {
                for t in g.tensors() {
                    proptest::prop_assert!(t.offset + t.size <= b.len());
                    let _ = g.data(t);
                }
                for (_, v) in g.metadata() {
                    if let Value::Array(a) = v { let _ = a.iter().count(); }
                }
            }
        }

        #[test]
        fn never_panics_on_random_bytes(b in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..512)) {
            let mut b = b;
            if b.len() >= 8 { b[..4].copy_from_slice(b"GGUF"); b[4..8].copy_from_slice(&3u32.to_le_bytes()); }
            let _ = Gguf::parse(&b);
        }

        #[test]
        fn never_panics_on_truncation(cut in 0usize..400) {
            let b = sample();
            let _ = Gguf::parse(&b[..cut.min(b.len())]);
        }
    }
}
