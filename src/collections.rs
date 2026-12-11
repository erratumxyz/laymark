// Derived from evmole (https://github.com/cdump/evmole), copyright (c) 2023 Maxim Andreev,
// MIT licence (LICENSE-evmole in the repository root). Modified for laymark.

type HashBuilder = foldhash::fast::FixedState;

pub(crate) type HashMap<K, V> = std::collections::HashMap<K, V, HashBuilder>;
pub(crate) type HashSet<K> = std::collections::HashSet<K, HashBuilder>;
pub(crate) type IndexMap<K, V> = indexmap::IndexMap<K, V, HashBuilder>;
