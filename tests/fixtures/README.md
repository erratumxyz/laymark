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
