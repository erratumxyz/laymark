# pragma version 0.4.3
struct Pos:
    a: uint256
    b: address
owner: public(address)
paused: public(bool)
small: public(uint8)
total: public(uint256)
bal: public(HashMap[address, uint256])
allow: public(HashMap[address, HashMap[address, uint256]])
arr: public(DynArray[uint256, 10])
name: public(String[64])
pos: public(Pos)
fixed: public(uint256[3])

@deploy
def __init__():
    self.owner = msg.sender

@external
def set_all(x: uint256, who: address):
    assert msg.sender == self.owner
    self.paused = not self.paused
    self.small = convert(x % 256, uint8)
    self.total += x
    self.bal[who] = x
    self.allow[who][msg.sender] = x
    self.arr.append(x)
    self.name = "hello"
    self.pos.b = who
    self.fixed[x % 3] = x
