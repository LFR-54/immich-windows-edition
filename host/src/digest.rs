//! Short digest (FNV-1a), the same from one version of the program to the next, unlike the one in the standard
//! library. It recognizes a content, it protects nothing.

pub fn of(bytes: &[u8]) -> u64 {
  bytes.iter().fold(0xcbf2_9ce4_8422_2325, |digest, byte| (digest ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn values_are_those_of_the_published_algorithm() {
    assert_eq!((of(b""), of(b"a"), of(b"foobar")), (0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c, 0x8594_4171_f739_67e8));
  }
}
