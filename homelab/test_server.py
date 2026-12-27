import hashlib
import os
import tempfile
import unittest
from pathlib import Path

os.environ["DATA_DIR"] = tempfile.mkdtemp(prefix="cb_homelab_test_")
os.environ["CARTRIDGEBAY_TOKEN"] = "secret-test-token"
os.environ["MAX_SNAPSHOTS_PER_GAME"] = "3"

from fastapi.testclient import TestClient  # noqa: E402
import server  # noqa: E402

AUTH = {"Authorization": "Bearer secret-test-token"}


class HomelabServerTests(unittest.TestCase):
    def setUp(self):
        self.client = TestClient(server.app)

    def test_health_and_auth(self):
        r = self.client.get("/api/health")
        self.assertEqual(r.status_code, 200)
        data = r.json()
        self.assertTrue(data["ok"])
        self.assertTrue(data["auth_required"])

        # Protected endpoint without token fails
        self.assertEqual(self.client.get("/api/catalog").status_code, 401)
        # With token succeeds
        self.assertEqual(self.client.get("/api/catalog", headers=AUTH).status_code, 200)

    def test_dashboard_html_served(self):
        r = self.client.get("/")
        self.assertEqual(r.status_code, 200)
        self.assertIn("Cartucheira Homelab", r.text)

    def test_catalog_sync_roundtrip(self):
        payload = {
            "host_name": "fedora-test",
            "drives": [{"id": "internal", "nickname": "Interno", "bay_code": "INT-01", "is_online": True, "game_count": 1}],
            "games": [{"id": "steam:409710", "title": "BioShock Remastered", "drive_id": "internal", "size_bytes": 1000}],
        }
        r = self.client.post("/api/catalog/sync", json=payload, headers=AUTH)
        self.assertEqual(r.status_code, 200)
        cat = self.client.get("/api/catalog", headers=AUTH).json()
        self.assertEqual(len(cat["drives"]), 1)
        self.assertEqual(cat["games"][0]["title"], "BioShock Remastered")

    def test_save_snapshot_dedup_and_download(self):
        blob = b"fake-zstd-save-payload-123456"
        expected_sha = hashlib.sha256(blob).hexdigest()
        r1 = self.client.post(
            "/api/saves/snapshots?game_id=cyber&game_title=Cyberpunk&source=hydra&note=antes+mod",
            content=blob,
            headers=AUTH,
        )
        self.assertEqual(r1.status_code, 200)
        self.assertFalse(r1.json()["deduplicated"])
        snap_id = r1.json()["snapshot"]["id"]

        # Uploading identical content deduplicates cleanly
        r2 = self.client.post(
            "/api/saves/snapshots?game_id=cyber&game_title=Cyberpunk&source=hydra&note=repetido",
            content=blob,
            headers=AUTH,
        )
        self.assertEqual(r2.status_code, 200)
        self.assertTrue(r2.json()["deduplicated"])
        self.assertEqual(r2.json()["snapshot"]["id"], snap_id)

        # Download verifies exact bytes and SHA header
        dl = self.client.get(f"/api/saves/snapshots/{snap_id}/download", headers=AUTH)
        self.assertEqual(dl.status_code, 200)
        self.assertEqual(dl.content, blob)
        self.assertEqual(dl.headers["x-snapshot-sha256"], expected_sha)

    def test_cold_storage_upload_download_delete(self):
        blob = b"cold-archive-stream-bytes" * 100
        expected_sha = hashlib.sha256(blob).hexdigest()
        r = self.client.post(
            "/api/cold-storage/upload?game_id=g1&title=Control&source=heroic_gog&platform=pc&original_size_bytes=5000",
            content=blob,
            headers=AUTH,
        )
        self.assertEqual(r.status_code, 200)
        arch = r.json()
        self.assertEqual(arch["sha256"], expected_sha)

        dl = self.client.get(f"/api/cold-storage/{arch['id']}/download", headers=AUTH)
        self.assertEqual(dl.status_code, 200)
        self.assertEqual(dl.content, blob)

        self.assertEqual(self.client.delete(f"/api/cold-storage/{arch['id']}", headers=AUTH).status_code, 200)

    def test_remote_action_queue(self):
        r = self.client.post(
            "/api/queue",
            json={"action_type": "restore_cold_archive", "payload": {"archive_id": "abc", "target_drive_id": "internal"}},
            headers=AUTH,
        )
        self.assertEqual(r.status_code, 200)
        qid = r.json()["id"]
        pend = self.client.get("/api/queue?status=pending", headers=AUTH).json()
        self.assertTrue(any(item["id"] == qid for item in pend))

        ack = self.client.post(f"/api/queue/{qid}/ack", json={"status": "done", "result_message": "ok"}, headers=AUTH)
        self.assertEqual(ack.status_code, 200)
        self.assertEqual(ack.json()["status"], "done")


if __name__ == "__main__":
    unittest.main()
