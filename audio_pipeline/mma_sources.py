"""Generate isolated sources in an MMAudio environment, keeping one model resident."""

from pathlib import Path
import argparse
import soundfile as sf
import torch
from mmaudio.eval_utils import all_model_cfg, generate, load_video
from mmaudio.model.flow_matching import FlowMatching
from mmaudio.model.networks import get_my_mmaudio
from mmaudio.model.utils.features_utils import FeaturesUtils

PROMPTS = {
    "onset_01": "A single sharp snapping sound of breaking thick glass, crisp and dry",
    "onset_02": "A single electric spark snaps with a loud sharp crack, dry isolated sound",
    "onset_03": "Crystal shatters with a sharp bright metallic impact, close microphone",
    "onset_04": "A sharp cracking sound as ice fractures with a sparkling clink",
    "loop_bed": "Continuous airy swirling cosmic wind with resonant electrical humming, steady",
    "tail_decay": "Gentle shimmering glass chimes echo and fade in a cavern, magical sparkling",
    "accent_whoosh": "A sudden fast airy whoosh of wind slicing through air, sharp electric hiss",
    "foley": "An electric arc tears open with crackling sparks then a deep swirling airy rush fades away",
    "body": "Steady deep resonant wind howling through a pressurized metal tunnel, continuous low electrical hum, constant intensity",
}


@torch.inference_mode()
def run(args):
    model = all_model_cfg["small_44k"]
    model.download_if_needed()
    device = "cuda" if torch.cuda.is_available() else "cpu"
    net = get_my_mmaudio(model.model_name)
    net.load_weights(torch.load(model.model_path, map_location="cpu", weights_only=True))
    net.to(device).eval()
    features = (
        FeaturesUtils(
            tod_vae_ckpt=model.vae_path,
            synchformer_ckpt=model.synchformer_ckpt,
            mode=model.mode,
            need_vae_encoder=False,
        )
        .to(device)
        .eval()
    )
    flow = FlowMatching(min_sigma=0, inference_mode="euler", num_steps=25)
    args.out.mkdir(parents=True, exist_ok=True)
    prompts = PROMPTS
    if args.spell == "01_fire":
        from fire_prompts import PROMPTS as prompts
    elif args.spell == "02_wind_smoke":
        from wind_prompts import PROMPTS as prompts
    elif args.spell == "03_water_refraction":
        from water_prompts import PROMPTS as prompts
    for index, (role, prompt) in enumerate(prompts.items()):
        if args.dry_only and role == "foley":
            continue
        if args.body_only and role != "body":
            continue
        if args.foley_only and role != "foley":
            continue
        dst = args.out / (role + ".wav")
        if dst.exists():
            continue
        print("Rendering", role, flush=True)
        clip = sync = None
        seq = model.seq_cfg
        seq.duration = 4
        if role == "foley":
            video = load_video(args.video, 2.0)
            clip, sync = video.clip_frames[None], video.sync_frames[None]
            seq.duration = video.duration_sec
        net.update_seq_lengths(seq.latent_seq_len, seq.clip_seq_len, seq.sync_seq_len)
        audio = generate(
            clip,
            sync,
            [prompt],
            negative_text=["music, voices, talking, singing"],
            feature_utils=features,
            net=net,
            fm=flow,
            cfg_strength=4.5,
            rng=torch.Generator(device=device).manual_seed(args.seed + index),
            clip_batch_size_multiplier=4,
            sync_batch_size_multiplier=4,
        )
        sf.write(dst, audio[0].float().cpu().numpy().T, seq.sampling_rate, subtype="FLOAT")


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--video", type=Path, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument(
        "--spell",
        choices=[
            "00_konsole_summon",
            "01_fire",
            "02_wind_smoke",
            "03_water_refraction",
        ],
        default="00_konsole_summon",
    )
    roles = p.add_mutually_exclusive_group()
    roles.add_argument("--dry-only", action="store_true")
    roles.add_argument("--foley-only", action="store_true")
    roles.add_argument("--body-only", action="store_true")
    run(p.parse_args())
