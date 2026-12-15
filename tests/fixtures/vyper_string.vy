# @version ^0.3.3
owner: public(address)
name: public(String[64])
fixed: uint256[3]
total: uint256

@external
def setname(n: String[64]):
    self.name = n

@external
def get(i: uint256) -> uint256:
    return self.fixed[i]

@external
def put(i: uint256, v: uint256):
    self.fixed[i] = v
    self.total += v
