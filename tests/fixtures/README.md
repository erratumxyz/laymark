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
