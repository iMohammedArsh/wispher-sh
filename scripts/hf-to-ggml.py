#!/usr/bin/env python3
"""Turn a Hugging Face Whisper fine-tune (model.safetensors + config.json) into a ggml
file for whisper.cpp. Standard library only: no torch, no numpy, and nothing in the
download is executed (safetensors is a plain header plus bytes).

The mel filters and the vocabulary are copied from a ggml model Hams already has with
the same vocabulary size (any multilingual Whisper: fine-tunes keep the tokenizer).
Weight matrices are written as 32-bit floats for whisper.cpp's `quantize` to shrink.

    hf-to-ggml.py model.safetensors config.json ggml-small.bin out.bin
"""
import array
import json
import struct
import sys

MAGIC = 0x67676D6C
NAMES = [  # in this order: the longer names must be replaced first
    ("layers", "blocks"),
    ("self_attn.k_proj", "attn.key"),
    ("self_attn.q_proj", "attn.query"),
    ("self_attn.v_proj", "attn.value"),
    ("self_attn.out_proj", "attn.out"),
    ("self_attn_layer_norm", "attn_ln"),
    ("encoder_attn.q_proj", "cross_attn.query"),
    ("encoder_attn.v_proj", "cross_attn.value"),
    ("encoder_attn.k_proj", "cross_attn.key"),
    ("encoder_attn.out_proj", "cross_attn.out"),
    ("encoder_attn_layer_norm", "cross_attn_ln"),
    ("fc1", "mlp.0"),
    ("fc2", "mlp.2"),
    ("final_layer_norm", "mlp_ln"),
    ("encoder.layer_norm.", "encoder.ln_post."),
    ("encoder.embed_positions.weight", "encoder.positional_embedding"),
    ("decoder.layer_norm.", "decoder.ln."),
    ("decoder.embed_positions.weight", "decoder.positional_embedding"),
    ("decoder.embed_tokens.weight", "decoder.token_embedding.weight"),
]


def ggml_name(key):
    key = key.removeprefix("model.")
    for old, new in NAMES:
        key = key.replace(old, new)
    return key


def read_donor(path, n_vocab, n_mels):
    """The mel filter and vocabulary sections of an existing ggml model, as bytes."""
    with open(path, "rb") as f:
        magic, vocab, *_, mels, _ftype = struct.unpack("<I11i", f.read(48))
        if magic != MAGIC or vocab != n_vocab or mels != n_mels:
            sys.exit(f"{path} doesn't match: {vocab} tokens and {mels} mel bands, need {n_vocab} and {n_mels}")
        head = f.read(8)
        rows, cols = struct.unpack("<2i", head)
        filters = head + f.read(rows * cols * 4)
        count = f.read(4)
        words = [count]
        for _ in range(struct.unpack("<i", count)[0]):
            size = f.read(4)
            words += [size, f.read(struct.unpack("<i", size)[0])]
        return filters, b"".join(words)


def as_f16(raw):
    values = array.array("f", raw)
    return struct.pack(f"<{len(values)}e", *values)


def main(weights_path, config_path, donor_path, out_path):
    config = json.load(open(config_path))
    hparams = [
        config["vocab_size"], config["max_source_positions"], config["d_model"],
        config["encoder_attention_heads"], config["encoder_layers"], config["max_target_positions"],
        config["d_model"], config["decoder_attention_heads"], config["decoder_layers"],
        config["num_mel_bins"], 1,  # ftype 1: mostly 16-bit
    ]
    filters, vocabulary = read_donor(donor_path, config["vocab_size"], config["num_mel_bins"])
    with open(weights_path, "rb") as weights, open(out_path, "wb") as out:
        length = struct.unpack("<Q", weights.read(8))[0]
        header = json.loads(weights.read(length))
        header.pop("__metadata__", None)
        start = 8 + length
        out.write(struct.pack("<I11i", MAGIC, *hparams) + filters + vocabulary)
        written = 0
        for key, info in header.items():
            if key.startswith("proj_out"):
                continue  # the same matrix as the token embedding
            name = ggml_name(key)
            if info["dtype"] != "F32":
                sys.exit(f"{key} is {info['dtype']}; only F32 weights are handled")
            shape = info["shape"]
            weights.seek(start + info["data_offsets"][0])
            data = weights.read(info["data_offsets"][1] - info["data_offsets"][0])
            if name in ("encoder.conv1.bias", "encoder.conv2.bias"):
                shape = [shape[0], 1]
            ftype = 0
            if name in ("encoder.conv1.weight", "encoder.conv2.weight"):
                data, ftype = as_f16(data), 1  # whisper.cpp wants these 16-bit
            encoded = name.encode()
            out.write(struct.pack("<3i", len(shape), len(encoded), ftype))
            out.write(struct.pack(f"<{len(shape)}i", *reversed(shape)))
            out.write(encoded + data)
            written += 1
    print(f"wrote {written} tensors to {out_path}")


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    main(*sys.argv[1:])
