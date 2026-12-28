"""Makes the text sets of E7a and their vectors. Run through sealed.sh, in two
steps, since the data folder is read-only in the box: results go to /work/out.

  embed.py texts      chooses the texts
  embed.py vectors    embeds them with all-MiniLM-L6-v2 (384 dimensions)
"""
import csv, json, re, sys, time

RAW, OUT = "/work/data/raw", "/work/out"
CHUNKS, QUERIES = 100_000, 300


def paragraphs(name):
    csv.field_size_limit(1 << 30)
    with open(f"{RAW}/wikitext-103/{name}.csv", encoding="utf-8", newline="") as f:
        for row in csv.reader(f):
            for line in row[0].split("\n"):
                line = " ".join(line.split())
                if not line.startswith("=") and 40 <= len(line.split()) <= 300 and "<unk>" not in line[:200]:
                    yield line


def texts():
    seen, chosen = set(), []
    for text in paragraphs("train"):
        if text not in seen:
            seen.add(text)
            chosen.append(text)
        if len(chosen) == CHUNKS:
            break
    # Questions to these: first sentences of articles that are not among them.
    asked = [t.split(" . ")[0] for t in paragraphs("test") if t not in seen]
    step = len(asked) // QUERIES
    write("wiki", chosen)
    write("wiki-queries", asked[::step][:QUERIES])
    abstracts = [json.loads(l) for l in open(f"{RAW}/data/corpus.jsonl", encoding="utf-8")]
    flat = lambda t: re.sub(r"\s+", " ", t)
    write("scifact-texts", [f"{a['doc_id']}\t{flat(a['title'] + ' ' + ' '.join(a['abstract']))}" for a in abstracts])
    claims = [json.loads(l) for name in ("train", "dev") for l in open(f"{RAW}/data/claims_{name}.jsonl", encoding="utf-8")]
    write("scifact-claims", [f"{flat(c['claim'])}\t{' '.join(c['evidence'])}" for c in claims if c["evidence"]])


def write(name, lines):
    with open(f"{OUT}/{name}.tsv", "w", encoding="utf-8") as f:
        f.writelines(line + "\n" for line in lines)
    print(name, len(lines), "texts")


def vectors():
    sys.path.insert(0, "/work/py")
    import numpy as np, onnxruntime as ort
    from tokenizers import Tokenizer
    tokenizer = Tokenizer.from_file(f"{RAW}/onnx/tokenizer.json")
    model = ort.InferenceSession(f"{RAW}/onnx/model.onnx", providers=["CPUExecutionProvider"])
    for name, column, tokens in [("scifact-claims", 0, 256), ("scifact-texts", 1, 256), ("wiki-queries", 0, 128), ("wiki", 0, 128)]:
        tokenizer.enable_truncation(tokens)
        tokenizer.enable_padding()
        lines = [l.rstrip("\n").split("\t")[column] for l in open(f"{OUT}/{name}.tsv", encoding="utf-8")]
        order = sorted(range(len(lines)), key=lambda i: len(lines[i]))
        all_vectors, start = np.zeros((len(lines), 384), dtype="<f4"), time.time()
        for at in range(0, len(order), 64):
            part = order[at:at + 64]
            enc = tokenizer.encode_batch([lines[i] for i in part])
            ids = np.array([e.ids for e in enc], dtype=np.int64)
            mask = np.array([e.attention_mask for e in enc], dtype=np.int64)
            hidden = model.run(None, {"input_ids": ids, "attention_mask": mask, "token_type_ids": np.zeros_like(ids)})[0]
            weight = mask[..., None].astype(np.float32)
            mean = (hidden * weight).sum(1) / weight.sum(1)
            all_vectors[part] = mean / np.linalg.norm(mean, axis=1, keepdims=True)
        all_vectors.tofile(f"{OUT}/{name}.f32")
        print(name, len(lines), f"{time.time() - start:.0f} s", flush=True)


{"texts": texts, "vectors": vectors}[sys.argv[1]]()
