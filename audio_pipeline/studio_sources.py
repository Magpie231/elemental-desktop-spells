"""Licensed source generation. Hero makes paid requests only when explicitly invoked."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from urllib.request import Request, urlopen
import numpy as np
import soundfile as sf

BEDS = {
    "body": "Continuous low resonant pressurized wind, steady arcane hum, constant intensity",
    "loop_bed": "Continuous stereo arcane storm, resonant airy wind through a cavern of crystal, steady hum",
    "tail_decay": "Wide glassy chimes, isolated electric sparks trailing into a soft airy decay",
    "accent_whoosh": "Fast close dry whipping whoosh and tearing electrical crackle",
}
HITS = ["crystalline stone splits", "bright glass snap", "electric discharge", "ice splinters"]


def generate(folder, video, tier, seed):
    if tier == "hero":
        root = Path(os.environ["HUNYUAN_DIR"])
        subprocess.run(
            [
                os.environ["HUNYUAN_PYTHON"],
                "infer.py",
                "--single_video",
                video,
                "--model_path",
                os.environ["HUNYUAN_WEIGHTS"],
                "--output_dir",
                folder,
                "--single_prompt",
                "Electric portal tears open with a crackle and a resonant impact",
            ],
            check=True,
            cwd=root,
        )
        shutil.move(folder / (video.stem + "_generated.wav"), folder / "foley.wav")
    subprocess.run(
        [os.environ["STABLE_AUDIO_PYTHON"], Path(__file__).resolve(), folder, tier, str(seed)],
        check=True,
    )
    if tier == "hero":
        for i, hit in enumerate(HITS, 1):
            payload = dict(
                text=f"Dry isolated sharp impact, {hit}, crisp attack, no reverb",
                duration_seconds=1.0,
                model_id="eleven_text_to_sound_v2",
            )
            req = Request(
                "https://api.elevenlabs.io/v1/sound-generation?output_format=pcm_48000",
                data=json.dumps(payload).encode(),
                headers={
                    "Content-Type": "application/json",
                    "xi-api-key": os.environ["ELEVENLABS_API_KEY"],
                },
            )
            with urlopen(req, timeout=90) as res:
                pcm = np.frombuffer(res.read(), "<i2")
            sf.write(folder / f"onset_{i:02}.wav", pcm, 48000)


if __name__ == "__main__":
    from stable_audio_3 import StableAudioModel

    folder, tier, seed = sys.argv[1:]
    model = StableAudioModel.from_pretrained("medium" if tier == "hero" else "small-sfx")
    prompts = BEDS.copy()
    if tier == "preview":
        prompts.update(
            {f"onset_{i:02}": f"A sharp dry impact, {hit}" for i, hit in enumerate(HITS, 1)}
        )
    for i, (role, prompt) in enumerate(prompts.items()):
        audio = model.generate(prompt=prompt, duration=4, seed=int(seed) + i)
        sf.write(
            Path(folder) / (role + ".wav"),
            audio[0].detach().float().cpu().numpy().T,
            model.model.sample_rate,
            subtype="FLOAT",
        )
