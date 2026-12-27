// (mode, size, encodedSize, fnv(encoded))
pub const LZSS: &[(u32, usize, usize, u64)] = &[
    (0, 1, 2, 0x0a39fe07b6a459ee),
    (0, 2, 4, 0x21297d62b5e4e7af),
    (0, 3, 5, 0x6c4fb918fe46ba48),
    (0, 18, 22, 0xa45fee7bf8f1ffbd),
    (0, 19, 23, 0x3dcb7865af2b5b9f),
    (0, 100, 114, 0xa40edc345846d5fd),
    (0, 4096, 4609, 0x9e689c10acb56da2),
    (0, 8191, 9212, 0x7dd7aae08f1737bb),
    (0, 8192, 9214, 0x3d3b05f649e150f2),
    (0, 8193, 9216, 0xd6ace3949ab824f7),
    (0, 20000, 22486, 0x6c54c046bda9d14d),
    (0, 70000, 78701, 0xfef2752d40fe35e9),
    (1, 1, 2, 0x09e1a207b65947c4),
    (1, 2, 4, 0xd4df8ea39c764aa4),
    (1, 3, 5, 0xfd1b430067b9ac2f),
    (1, 18, 20, 0x9cb36e9ad1a30957),
    (1, 19, 20, 0x84ebb9066c070d00),
    (1, 100, 85, 0x7a21d13d7d9b1906),
    (1, 4096, 1800, 0x917141bf290cba83),
    (1, 8191, 3289, 0xc89bcdd82f5a6424),
    (1, 8192, 3284, 0x35c5a6267e7b9a69),
    (1, 8193, 3299, 0x57c3cd92a5456747),
    (1, 20000, 7442, 0x259644bb00de3bcb),
    (1, 70000, 24913, 0xc88b7d6e042855b1),
    (2, 1, 2, 0x09e58807b65d046d),
    (2, 2, 4, 0x201cbaa97eacb1b5),
    (2, 3, 5, 0x28538301a272212f),
    (2, 18, 11, 0x29b4695c336f46ed),
    (2, 19, 11, 0x29b3e95c336e6d6d),
    (2, 100, 47, 0xdf8ef80e2ccbf016),
    (2, 4096, 547, 0x79868f95545f68bf),
    (2, 8191, 1058, 0xa66c76758587d6df),
    (2, 8192, 1059, 0xdcbbd8b23452079d),
    (2, 8193, 1060, 0xaa84abcf0ea2e51f),
    (2, 20000, 2535, 0x879072832886ee16),
    (2, 70000, 8785, 0x3199363df767f094),
];

// (size, xorValue, xorValueInc, chunkSize, maxBytes, fnv(Encrypt), fnv(Decrypt))
pub const CRYPT: &[(usize, u8, u8, i32, i32, u64, u64)] = &[
    (12, 0x1b, 0x37, 0xc, 0x400, 0x42de5a49ab34bd35, 0x5b33125dc41c5f91),
    (5, 0x1b, 0x37, 0x40, 0x2800, 0x80f8f96cb1869397, 0x80f8f96cb1869397),
    (67, 0x51, 0xe9, 0x40, 0x3000, 0x3b25b763b0358a82, 0xe1ac5b413ad94698),
    (1001, 0x3e, 0x9b, 0x80, 0x400, 0xe985f694373c3d01, 0x8443831cc79f1d5d),
    (20000, 0xc1, 0x51, 0x1400, 0x2000, 0xdc339046653fd97a, 0xeead3f2a51d7ae9a),
    (4097, 0xab, 0xcd, 0x200, 0x1000, 0x1ae17e89c7404c6c, 0x9ab0dc1e0db0ef66),
    (64, 0x99, 0x37, 0x400, 0x1000, 0x2d4d6b6d7784b680, 0x2d4d6b6d7784b680),
    (100, 0x35, 0x97, 0x80, 0x2800, 0xcd0c7295612e3c40, 0xc56a26f8f1a8aad6),
];

// Rng::GetRandomU16, seed 0x1234
pub const RNG_U16: [u16; 8] = [0x7ac4, 0x1e86, 0x8d8c, 0xd9a6, 0xa90f, 0x67b3, 0x30c2, 0x067d];
