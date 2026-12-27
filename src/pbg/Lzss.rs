pub const LZSS_OFFSET_BITS: u32 = 13;
pub const LZSS_LENGTH_BITS: u32 = 4;
pub const LZSS_DICTSIZE: usize = 1 << LZSS_OFFSET_BITS;

const LZSS_BREAKEVEN: i32 = 3;
const LZSS_LOOKAHEAD_MAX: usize = (1 << LZSS_LENGTH_BITS) + LZSS_BREAKEVEN as usize - 1;
const LZSS_DICTSIZE_MASK: usize = LZSS_DICTSIZE - 1;

fn LZSS_DICTPOS_MOD(pos: usize, amount: usize) -> usize {
    (pos + amount) & LZSS_DICTSIZE_MASK
}

#[derive(Clone, Copy, Default)]
struct TreeNode {
    parent: usize,
    left: usize,
    right: usize,
}

struct BitWriter {
    out: Vec<u8>,
    outBits: u8,
    outBitMask: u8,
}

impl BitWriter {
    fn PackBit(&mut self, bit: bool) {
        if bit {
            self.outBits |= self.outBitMask;
        }
        self.outBitMask >>= 1;
        if self.outBitMask == 0 {
            self.out.push(self.outBits);
            self.outBits = 0;
            self.outBitMask = 0x80;
        }
    }

    fn PackBits(&mut self, bitCount: u32, value: u32) {
        let mut bitfieldMask = 1u32 << (bitCount - 1);
        while bitfieldMask != 0 {
            self.PackBit(value & bitfieldMask != 0);
            bitfieldMask >>= 1;
        }
    }
}

struct BitReader<'a> {
    input: &'a [u8],
    pos: usize,
    currByte: u8,
    inBitMask: u8,
}

impl BitReader<'_> {
    fn UnpackBit(&mut self) -> u32 {
        if self.inBitMask == 0x80 {
            // Reading past the end yields zero bits, as in the original.
            self.currByte = match self.input.get(self.pos) {
                Some(&byte) => {
                    self.pos += 1;
                    byte
                }
                None => 0,
            };
        }
        let bit = u32::from(self.currByte & self.inBitMask != 0);
        self.inBitMask >>= 1;
        if self.inBitMask == 0 {
            self.inBitMask = 0x80;
        }
        bit
    }

    fn UnpackBits(&mut self, bitCount: u32) -> u32 {
        let mut value = 0;
        for _ in 0..bitCount {
            value = (value << 1) | self.UnpackBit();
        }
        value
    }
}

/// The static `m_Tree` and `m_Dict` of the original are per-instance here.
pub struct Lzss {
    m_Tree: Vec<TreeNode>,
    m_Dict: Vec<u8>,
}

impl Lzss {
    fn InitEncoderState() -> Lzss {
        Lzss {
            m_Tree: vec![TreeNode::default(); LZSS_DICTSIZE + 1],
            m_Dict: vec![0; LZSS_DICTSIZE],
        }
    }

    pub fn Encode(input: &[u8]) -> Vec<u8> {
        let mut writer = BitWriter { out: Vec::new(), outBits: 0, outBitMask: 0x80 };
        let mut state = Lzss::InitEncoderState();
        let mut inCursor = 0;
        let mut dictHead = 1usize;

        let mut maxMatchLength = 0usize;
        while maxMatchLength < LZSS_LOOKAHEAD_MAX && inCursor < input.len() {
            state.m_Dict[dictHead + maxMatchLength] = input[inCursor];
            inCursor += 1;
            maxMatchLength += 1;
        }

        state.InitTree(dictHead);

        let mut matchLength = 0usize;
        let mut matchOffset = 0usize;

        while maxMatchLength > 0 {
            if matchLength > maxMatchLength {
                matchLength = maxMatchLength;
            }

            let bytesToCopyToDict;
            if matchLength < LZSS_BREAKEVEN as usize {
                bytesToCopyToDict = 1;
                writer.PackBit(true);
                writer.PackBits(8, u32::from(state.m_Dict[dictHead]));
            } else {
                writer.PackBit(false);
                writer.PackBits(LZSS_OFFSET_BITS, matchOffset as u32);
                writer.PackBits(LZSS_LENGTH_BITS, matchLength as u32 - LZSS_BREAKEVEN as u32);
                bytesToCopyToDict = matchLength;
            }

            for _ in 0..bytesToCopyToDict {
                state.DeleteString(LZSS_DICTPOS_MOD(dictHead, LZSS_LOOKAHEAD_MAX));

                if inCursor < input.len() {
                    state.m_Dict[LZSS_DICTPOS_MOD(dictHead, LZSS_LOOKAHEAD_MAX)] = input[inCursor];
                    inCursor += 1;
                } else {
                    maxMatchLength -= 1;
                }

                dictHead = LZSS_DICTPOS_MOD(dictHead, 1);

                if maxMatchLength != 0 {
                    matchLength = state.AddString(dictHead, &mut matchOffset);
                }
            }
        }

        writer.PackBit(false);
        writer.PackBits(LZSS_OFFSET_BITS, 0);
        // As in the original, the last partial byte (all zero bits) is not written.
        writer.out
    }

    /// Returns `None` if the data would overflow `outSize` bytes.
    pub fn Decode(input: &[u8], outSize: usize) -> Option<Vec<u8>> {
        let mut reader = BitReader { input, pos: 0, currByte: 0, inBitMask: 0x80 };
        let mut dict = vec![0u8; LZSS_DICTSIZE];
        let mut out = vec![0u8; outSize];
        let mut outCursor = 0;
        let mut dictHead = 1usize;

        loop {
            if reader.UnpackBit() != 0 {
                let byte = reader.UnpackBits(8) as u8;
                *out.get_mut(outCursor)? = byte;
                outCursor += 1;
                dict[dictHead] = byte;
                dictHead = LZSS_DICTPOS_MOD(dictHead, 1);
            } else {
                let matchOffset = reader.UnpackBits(LZSS_OFFSET_BITS) as usize;
                if matchOffset == 0 {
                    break;
                }
                let matchLength = reader.UnpackBits(LZSS_LENGTH_BITS) as usize + 2;
                for i in 0..=matchLength {
                    let byte = dict[LZSS_DICTPOS_MOD(matchOffset, i)];
                    *out.get_mut(outCursor)? = byte;
                    outCursor += 1;
                    dict[dictHead] = byte;
                    dictHead = LZSS_DICTPOS_MOD(dictHead, 1);
                }
            }
        }

        Some(out)
    }

    fn InitTree(&mut self, root: usize) {
        self.m_Tree[LZSS_DICTSIZE].right = root;
        self.m_Tree[root] = TreeNode { parent: LZSS_DICTSIZE, left: 0, right: 0 };
    }

    fn AddString(&mut self, newNode: usize, matchPosition: &mut usize) -> usize {
        if newNode == 0 {
            return 0;
        }

        let mut testNode = self.m_Tree[LZSS_DICTSIZE].right;
        let mut matchLength = 0;

        loop {
            let mut i = 0;
            let mut delta = 0i32;
            while i < LZSS_LOOKAHEAD_MAX {
                delta = i32::from(self.m_Dict[LZSS_DICTPOS_MOD(newNode, i)])
                    - i32::from(self.m_Dict[LZSS_DICTPOS_MOD(testNode, i)]);
                if delta != 0 {
                    break;
                }
                i += 1;
            }

            if i >= matchLength {
                matchLength = i;
                *matchPosition = testNode;

                if matchLength >= LZSS_LOOKAHEAD_MAX {
                    self.ReplaceNode(testNode, newNode);
                    return matchLength;
                }
            }

            let child = if delta >= 0 { self.m_Tree[testNode].right } else { self.m_Tree[testNode].left };

            if child == 0 {
                if delta >= 0 {
                    self.m_Tree[testNode].right = newNode;
                } else {
                    self.m_Tree[testNode].left = newNode;
                }
                self.m_Tree[newNode] = TreeNode { parent: testNode, left: 0, right: 0 };
                return matchLength;
            }

            testNode = child;
        }
    }

    fn DeleteString(&mut self, p: usize) {
        if self.m_Tree[p].parent == 0 {
            return;
        }

        if self.m_Tree[p].right == 0 {
            self.ContractNode(p, self.m_Tree[p].left);
        } else if self.m_Tree[p].left == 0 {
            self.ContractNode(p, self.m_Tree[p].right);
        } else {
            let replacement = self.FindNextNode(p);
            self.DeleteString(replacement);
            self.ReplaceNode(p, replacement);
        }
    }

    fn ContractNode(&mut self, oldNode: usize, newNode: usize) {
        self.m_Tree[newNode].parent = self.m_Tree[oldNode].parent;

        let parent = self.m_Tree[oldNode].parent;
        if self.m_Tree[parent].right == oldNode {
            self.m_Tree[parent].right = newNode;
        } else {
            self.m_Tree[parent].left = newNode;
        }
        self.m_Tree[oldNode].parent = 0;
    }

    fn ReplaceNode(&mut self, oldNode: usize, newNode: usize) {
        let parent = self.m_Tree[oldNode].parent;

        if self.m_Tree[parent].left == oldNode {
            self.m_Tree[parent].left = newNode;
        } else {
            self.m_Tree[parent].right = newNode;
        }
        self.m_Tree[newNode] = self.m_Tree[oldNode];
        let left = self.m_Tree[newNode].left;
        self.m_Tree[left].parent = newNode;
        let right = self.m_Tree[newNode].right;
        self.m_Tree[right].parent = newNode;
        self.m_Tree[oldNode].parent = 0;
    }

    fn FindNextNode(&self, node: usize) -> usize {
        let mut next = self.m_Tree[node].left;
        while self.m_Tree[next].right != 0 {
            next = self.m_Tree[next].right;
        }
        next
    }
}
