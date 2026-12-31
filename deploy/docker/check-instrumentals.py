#!/usr/bin/env python3
"""Check the instrumental Compose presets and Demucs device selection."""

import json
import os
from pathlib import Path
import runpy
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]


def services(*overrides):
    command = ["docker", "compose", "--env-file", "deploy/docker/example.env"]
    for filename in ("compose.yaml", *overrides):
        command.extend(("-f", filename))
    command.extend(("config", "--format", "json"))
    environment = dict(os.environ, KARAOKE_SEPARATOR_CACHE_DIR="/tmp/karaoke-compose-test")
    return json.loads(subprocess.check_output(command, cwd=ROOT, env=environment))["services"]


class InstrumentalConfiguration(unittest.TestCase):
    def test_each_preset_builds_the_one_image_it_runs(self):
        instrumental = "compose.instrumentals.yaml"
        presets = (
            ((), "karaoke:local", None),
            ((instrumental,), "karaoke:instrumentals", "instrumentals"),
            ((instrumental, "compose.instrumentals.cpu.yaml"), "karaoke:instrumentals", "instrumentals"),
        )
        for overrides, image, target in presets:
            with self.subTest(overrides=overrides):
                configured = services(*overrides)
                self.assertEqual(list(configured), ["karaoke"])
                self.assertEqual(configured["karaoke"]["build"].get("target"), target)
                self.assertEqual(configured["karaoke"]["image"], image)
                self.assertEqual(configured["karaoke"]["pull_policy"], "never")

    def test_default_instrumental_service_requests_cuda(self):
        configured = services("compose.instrumentals.yaml")
        karaoke = configured["karaoke"]
        self.assertEqual(karaoke["build"]["args"]["KARAOKE_TORCH_VARIANT"], "cu126")
        self.assertIn("_cu126_", karaoke["environment"]["KARAOKE_SEPARATOR_CACHE_KEY"])
        self.assertTrue(karaoke["gpus"])

    def test_explicit_cpu_service_drops_the_gpu_request(self):
        karaoke = services("compose.instrumentals.yaml", "compose.instrumentals.cpu.yaml")["karaoke"]
        self.assertEqual(karaoke["build"]["args"]["KARAOKE_TORCH_VARIANT"], "cpu")
        self.assertIn("_cpu_", karaoke["environment"]["KARAOKE_SEPARATOR_CACHE_KEY"])
        self.assertFalse(karaoke.get("gpus"))

    def test_demucs_respects_the_image_backend(self):
        device = runpy.run_path(str(ROOT / "deploy/docker/karaoke-demucs.py"))["select_device"]
        visible_gpu = SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: True))
        no_gpu = SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: False))
        with patch.dict(os.environ, KARAOKE_DEMUCS_VARIANT="cu126"):
            self.assertEqual(device(visible_gpu), "cuda")
            with self.assertRaisesRegex(RuntimeError, "CUDA is unavailable"):
                device(no_gpu)
        with patch.dict(os.environ, KARAOKE_DEMUCS_VARIANT="cpu"):
            self.assertEqual(device(visible_gpu), "cpu")


class OneContainerNetwork(unittest.TestCase):
    def test_karaoke_runs_on_its_own_network_and_publishes_both_ports(self):
        configured = services()
        karaoke = configured["karaoke"]
        self.assertNotIn("network_mode", karaoke)
        self.assertEqual(list(karaoke["networks"]), ["karaoke"])
        ports = {port["target"]: port for port in karaoke["ports"]}
        self.assertEqual(sorted(ports), [8787, 8788])
        self.assertEqual(ports[8787]["host_ip"], "192.168.1.20", "phones join on the LAN address")
        self.assertEqual(ports[8788]["host_ip"], "127.0.0.1", "host controls stay on this machine")
        environment = karaoke["environment"]
        self.assertEqual(environment["KARAOKE_GUEST_BIND"], "0.0.0.0:8787")
        self.assertEqual(environment["KARAOKE_HOST_BIND"], "0.0.0.0:8788")
        self.assertEqual(environment["KARAOKE_HOST_ORIGIN"], "http://127.0.0.1:8788")
        self.assertEqual(environment["KARAOKE_HOST_GATEWAY"], "10.187.87.1")

    def test_the_trusted_gateway_is_the_network_gateway(self):
        command = ["docker", "compose", "--env-file", "deploy/docker/example.env",
                   "config", "--format", "json"]
        environment = dict(os.environ, KARAOKE_DOCKER_SUBNET="10.9.8.0/24",
                           KARAOKE_DOCKER_GATEWAY="10.9.8.1", KARAOKE_HOST_PORT="9788")
        configured = json.loads(subprocess.check_output(command, cwd=ROOT, env=environment))
        network = configured["networks"]["karaoke"]
        self.assertEqual(network["ipam"]["config"], [{"subnet": "10.9.8.0/24", "gateway": "10.9.8.1"}])
        karaoke = configured["services"]["karaoke"]
        self.assertEqual(karaoke["environment"]["KARAOKE_HOST_GATEWAY"], "10.9.8.1")
        self.assertEqual(karaoke["environment"]["KARAOKE_HOST_ORIGIN"], "http://127.0.0.1:9788")
        self.assertIn("host.docker.internal=10.9.8.1", karaoke["extra_hosts"])
        host = next(port for port in karaoke["ports"] if port["target"] == 8788)
        self.assertEqual(host["published"], "9788")


if __name__ == "__main__":
    unittest.main()
