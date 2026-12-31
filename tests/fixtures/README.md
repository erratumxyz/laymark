Runtime bytecode for the tests. `namespaced.hex` is the `Namespaced` contract below, compiled with
solc 0.8.27 `--optimize --bin-runtime`; `vyper_t.hex` is `vyper_t.vy` compiled with vyper 0.4.3
`-f bytecode_runtime`. The packed example lives in `examples/`.

```solidity
/// @custom:storage-location erc7201:example.main
struct MainStorage { uint256 x; address y; }
contract Namespaced {
    // keccak256(abi.encode(uint256(keccak256("example.main")) - 1)) & ~bytes32(uint256(0xff))
    bytes32 private constant LOC = 0x183a6125c38840424c4a85fa12bab2ab606c4b6d0e7cc73c0c06ba5300eab500;
    function _s() private pure returns (MainStorage storage $) { assembly { $.slot := LOC } }
    function setX(uint256 v) external { _s().x = v; }
    function setY(address a) external { _s().y = a; }
    function x() external view returns (uint256) { return _s().x; }
}
```

`access.hex`, `pairs.hex`, `packed_writes.hex` and `packed_rmw.hex` are the runtime code of the
`.sol` files of the same names, compiled with solc 0.8.30 `--optimize --no-cbor-metadata
--bin-runtime` (`packed_rmw.sol` with `--via-ir` too). The tests check which functions are reported
as reading and writing their variables.

`word_rewrite.hex`, `narrow_read.hex`, `array_copy.hex`, `struct_field.hex`, `parity_word.hex` and
`string_helper.hex` are the runtime code of the `.sol` files of the same names, and
`diamond_array.hex` and `diamond_slots.hex` are that of the `SelectorArray` and `SelectorSlots`
contracts in `diamonds.sol`.
`parity_word.sol` is compiled with solc 0.6.12 `--optimize --bin-runtime` and the others with solc
0.8.30 `--optimize --no-cbor-metadata --bin-runtime` (`array_copy.sol` and `struct_field.sol` with
`--via-ir` too). Each source says what the compiled code does that the tests in `tests/layout.rs`
check.

Deployed code, read with `eth_getCode` on 2026-12-10, for the proxy tests:

| File | Contract |
| --- | --- |
| `proxy_usdc.hex` | USDC's proxy on Ethereum, `0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48` (OpenZeppelin's slot from before EIP-1967) |
| `usdc_implementation.hex` | the implementation it pointed to, `0x43506849d7c04f9138d1a2050bbf3a0c054402dd` |
| `clone_aerodrome_pool.hex` | an Aerodrome pool on Base, `0xcDAC0d6c6C59727a65F871236188350531885C43`, an EIP-1167 minimal proxy |
| `proxy_eip1967_comet.hex` | Compound's cUSDCv3 proxy on Ethereum, `0xc3d688B66703497DAA19211EEdff47f25384cdc3` (EIP-1967 slot) |
| `uniswap_v2_router.hex` | the Uniswap V2 router on Ethereum, `0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D`: real code, no storage variables |

`uups_small.hex` is not deployed code: it is the `Uups` contract below compiled with solc 0.8.27
`--optimize --optimizer-runs 200 --bin-runtime` (893 bytes). It names the EIP-1967 slot and
DELEGATECALLs in `upgradeToAndCall`, as a UUPS implementation does, but its fallback forwards
nothing, so it must not be called a proxy.

```solidity
contract Uups {
    bytes32 internal constant IMPL_SLOT = 0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc;
    address public owner;
    uint256 public count;
    function initialize(address o) external { require(owner == address(0), "init"); owner = o; }
    function bump() external { count += 1; }
    function upgradeToAndCall(address impl, bytes calldata data) external {
        require(msg.sender == owner, "owner");
        assembly { sstore(IMPL_SLOT, impl) }
        if (data.length > 0) { (bool ok,) = impl.delegatecall(data); require(ok, "call"); }
    }
    function proxiableUUID() external pure returns (bytes32) { return IMPL_SLOT; }
}
```

`needs_long_budget.hex` is deployed code: the contract at
`0x8a29c04c8137c108a98340d2934bd13c867d68bb` on Optimism, read with `eth_getCode` on 2026-12-11
(solc 0.8.34, optimizer on, 12,307 bytes, 10 variables). The analysis takes about 0.2 s in a release
build, but the budget is shared out between functions, so it takes several seconds of budget to clear
the `truncated` flag (more than 3 s in a release build, more than 20 s in a debug build). Neither the
40 ms nor the 2000 ms default finishes it, so the command line and MCP budget tests in
`tests/proxy.rs` use it to read which budget was used from the note it prints.

`vyper_0_2_16.hex`, `vyper_0_3_3.hex`, `vyper_0_3_7.hex` and `vyper_0_3_10.hex` are the runtime code of
`vyper_0_2_16.vy` (0.2.16, which has no `DynArray`) and `vyper_old.vy` (0.3.3, 0.3.7 and 0.3.10, only the
`# @version` line changed), compiled with `-f bytecode_runtime`. The four releases differ in their
dispatcher prologue, in where a map key is hashed, and in how the reentrancy lock is taken. The
compiler's own `-f layout` gives the slots the tests check: lock 0, owner 1, paused 2, total 3,
bal 4, allow 5, then for 0.3.x arr 6 (eleven slots) and fixed 17, and for 0.2.16 fixed 6.

`vyper_pause_0_3_3.hex` and `vyper_pause_0_4_3.hex` are the runtime code of `vyper_pause.vy` (0.3.3, and
0.4.3 with the `# @version` line changed): `owner` (address), `paused` and `killed` (bools set under a
check and cleared by a second function) and `total` at slots 0 to 3, with no lock. They check that a
flag handled like a reentrancy lock is not read as one.

`vyper_string_0_2_16.hex` and `vyper_string_0_3_3.hex` are the runtime code of `vyper_string.vy` (0.3.3,
and 0.2.16 with the `# @version` line changed): `owner` (address) at 0, `name: String[64]` at 1,
`fixed: uint256[3]` (at 5 in 0.2.16, where the string takes four slots, and at 4 in 0.3.3) and `total`
(at 8 and 7). The functions read and write the string and the array through word loops and a bounds
check; the tests check that the string's data words are not taken for an array.

`vyper_halted_0_3_3.hex` and `vyper_halted_0_3_7.hex` are the runtime code of `vyper_halted.vy` (0.3.3 and
0.3.7): `halted: public(bool)` at slot 0, set under a check and cleared by a second function, then
`owner` and `total`. The flag is handled like a reentrancy lock but has a getter, so the tests check it
is a bool even though its name is not in the name tables.

`vyper_append_0_3_3.hex` and `vyper_append_0_3_7.hex` are the runtime code of `vyper_append.vy` (0.3.3 and
0.3.7): `owner`, a private `arr: DynArray[uint256, 10]` at slot 1 that is only appended to, and `total`
at slot 12. The tests check that the array is one variable and its first element is not.
