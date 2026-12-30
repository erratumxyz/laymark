// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// solc 0.8.30 --optimize --no-cbor-metadata --bin-runtime

contract PackedMissing {
    uint128 private a;
    uint128 private b;

    function first() external view returns (uint256 out) {
        assembly { out := shl(128, sload(a.slot)) }
    }

    function touch() external {
        assembly {
            let slot := b.slot
            let word := sload(slot)
            let keep := sub(shl(128, 1), 1)
            sstore(slot, or(and(word, keep), shl(128, 1)))
        }
    }
}
