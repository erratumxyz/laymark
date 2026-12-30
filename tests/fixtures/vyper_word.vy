#pragma version 0.4.3
unused: uint256
marker: public(bytes32)

@external
def record_marker(word: bytes32):
    self.marker = word
