//! What Kotlin's `java.util.HashSet`/`HashMap` iterate in: where the Kotlin hands a store a
//! HashSet whose order shows (the meta of the expressions searched comes in their order) or
//! takes the first of one, the same order here.
//! (The dictionaries' translator re-exports it as `translator::java_hash`.)

/// Java's `hashCode()`
pub trait JavaHash {
    fn java_hash(&self) -> i32;
}

impl JavaHash for str {
    fn java_hash(&self) -> i32 {
        self.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
    }
}

impl JavaHash for &str {
    fn java_hash(&self) -> i32 {
        (**self).java_hash()
    }
}

impl JavaHash for String {
    fn java_hash(&self) -> i32 {
        self.as_str().java_hash()
    }
}

impl JavaHash for i64 {
    fn java_hash(&self) -> i32 {
        (*self ^ ((*self as u64) >> 32) as i64) as i32
    }
}

/// Kotlin's `Pair`
impl<A: JavaHash, B: JavaHash> JavaHash for (A, B) {
    fn java_hash(&self) -> i32 {
        self.0.java_hash().wrapping_mul(31).wrapping_add(self.1.java_hash())
    }
}

/// `keys` (distinct, in the order they were added) in the order a `HashSet()` they were added
/// to one by one iterates them: by bucket, then as they came. (Buckets of 8 or more, which
/// Java turns into trees, aren't: these sets are small.)
pub fn order<T: JavaHash>(keys: &mut [T]) {
    let mut capacity = 16usize;
    while keys.len() > capacity * 3 / 4 {
        capacity *= 2;
    }
    keys.sort_by_key(|k| {
        let h = k.java_hash() as u32;
        ((h ^ (h >> 16)) as usize) & (capacity - 1)
    });
}
