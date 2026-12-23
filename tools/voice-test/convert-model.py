"""Convert a fine-tuned Whisper large-v3-turbo from Hugging Face's format to
whisper.cpp's, so the engine Notch uses can run it.

    python convert-model.py <folder with model.safetensors and vocab.json> <any turbo ggml file> <out.bin>

A fine-tune changes only the weights, so the header, the audio filters and the
vocabulary are taken from a turbo file that already works. Then make it small:

    whisper-quantize.exe out.bin out-q5_0.bin q5_0

Needs only numpy. The mapping of names is the one in whisper.cpp's
models/convert-h5-to-ggml.py (MIT).
"""

import json
import re
import struct
import sys
from pathlib import Path

import numpy as np

RENAME = [
    (r"^model\.", ""),
    (r"\.layers\.", ".blocks."),
    (r"\.self_attn_layer_norm\.", ".attn_ln."),
    (r"\.encoder_attn_layer_norm\.", ".cross_attn_ln."),
    (r"\.final_layer_norm\.", ".mlp_ln."),
    (r"\.self_attn\.", ".attn."),
    (r"\.encoder_attn\.", ".cross_attn."),
    (r"\.k_proj\.", ".key."),
    (r"\.q_proj\.", ".query."),
    (r"\.v_proj\.", ".value."),
    (r"\.out_proj\.", ".out."),
    (r"\.fc1\.", ".mlp.0."),
    (r"\.fc2\.", ".mlp.2."),
    (r"^encoder\.layer_norm\.", "encoder.ln_post."),
    (r"^decoder\.layer_norm\.", "decoder.ln."),
    (r"\.embed_positions\.weight$", ".positional_embedding"),
    (r"^decoder\.embed_tokens\.", "decoder.token_embedding."),
]
# Kept at full precision, as whisper.cpp expects.
FULL = {"encoder.conv1.bias", "encoder.conv2.bias", "encoder.positional_embedding", "decoder.positional_embedding"}
DTYPES = {"F16": np.float16, "F32": np.float32}


def numbers(raw, dtype):
    if dtype == "BF16":  # the top half of a 32-bit float
        return (np.frombuffer(raw, np.uint16).astype(np.uint32) << 16).view(np.float32)
    return np.frombuffer(raw, DTYPES[dtype])


def base_header(path):
    """Everything before the weights, marked as 16-bit, and the vocabulary."""
    with open(path, "rb") as f:
        assert struct.unpack("<I", f.read(4))[0] == 0x67676D6C, "not a ggml file"
        params = list(struct.unpack("<11i", f.read(44)))
        params[-1] = 1
        start = f.tell()
        mels, bins = struct.unpack("<2i", f.read(8))
        f.seek(mels * bins * 4, 1)
        words = []
        for _ in range(struct.unpack("<i", f.read(4))[0]):
            words.append(f.read(struct.unpack("<I", f.read(4))[0]))
        end = f.tell()
        f.seek(start)
        return struct.pack("<I11i", 0x67676D6C, *params) + f.read(end - start), words


def check_vocab(folder, words):
    """The borrowed vocabulary must be the fine-tune's own."""
    printable = [*range(33, 127), *range(161, 173), *range(174, 256)]
    decode = {chr(b): b for b in printable}
    for i, b in enumerate(b for b in range(256) if b not in printable):
        decode[chr(256 + i)] = b
    own = json.loads((folder / "vocab.json").read_text(encoding="utf8"))
    for text, i in own.items():
        if i < len(words) and all(c in decode for c in text):
            assert bytes(decode[c] for c in text) == words[i], f"word {i} differs"


def main(folder, base, out):
    header, words = base_header(base)
    check_vocab(Path(folder), words)
    with open(Path(folder) / "model.safetensors", "rb") as f, open(out, "wb") as w:
        w.write(header)
        size = struct.unpack("<Q", f.read(8))[0]
        tensors = json.loads(f.read(size))
        count = 0
        for name, info in tensors.items():
            # The output layer is the word embedding again.
            if name in ("__metadata__", "proj_out.weight"):
                continue
            f.seek(8 + size + info["data_offsets"][0])
            raw = f.read(info["data_offsets"][1] - info["data_offsets"][0])
            data = numbers(raw, info["dtype"]).reshape(info["shape"])
            for pattern, to in RENAME:
                name = re.sub(pattern, to, name)
            if name in ("encoder.conv1.bias", "encoder.conv2.bias"):
                data = data.reshape(-1, 1)
            half = data.ndim >= 2 and name not in FULL
            data = data.astype(np.float16 if half else np.float32)
            key = name.encode()
            w.write(struct.pack("<3i", data.ndim, len(key), int(half)))
            w.write(struct.pack(f"<{data.ndim}i", *reversed(data.shape)))
            w.write(key)
            w.write(data.tobytes())
            count += 1
    print(f"{count} tensors written to {out}")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
