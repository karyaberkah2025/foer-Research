import unittest

from mizan_etd_worm_policy import validate_bucket_policy


def valid_policy():
    return {
        "Version": "2012-10-17",
        "Statement": [
            {
                "Sid": "DenyObjectDeletion",
                "Effect": "Deny",
                "Principal": "*",
                "Action": ["s3:DeleteObject", "s3:DeleteObjectVersion"],
                "Resource": "arn:aws:s3:::mizan-worm/mizan/etd-panel-approval-checkpoints/*",
            },
            {
                "Sid": "DenyInsecureTransport",
                "Effect": "Deny",
                "Principal": "*",
                "Action": "s3:*",
                "Resource": [
                    "arn:aws:s3:::mizan-worm",
                    "arn:aws:s3:::mizan-worm/*",
                ],
                "Condition": {"Bool": {"aws:SecureTransport": "false"}},
            },
        ],
    }


class EtDWormBucketPolicyTests(unittest.TestCase):
    def test_accepts_bucket_and_prefix_scoped_worm_policy(self):
        validate_bucket_policy(
            valid_policy(), "mizan-worm", "mizan/etd-panel-approval-checkpoints"
        )

    def test_rejects_delete_deny_for_another_bucket(self):
        policy = valid_policy()
        policy["Statement"][0]["Resource"] = "arn:aws:s3:::unrelated-bucket/*"
        with self.assertRaisesRegex(ValueError, "s3:DeleteObject"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_delete_deny_for_another_prefix(self):
        policy = valid_policy()
        policy["Statement"][0]["Resource"] = "arn:aws:s3:::mizan-worm/other-prefix/*"
        with self.assertRaisesRegex(ValueError, "s3:DeleteObject"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_restricted_principal(self):
        policy = valid_policy()
        policy["Statement"][0]["Principal"] = {"AWS": "arn:aws:iam::123456789012:root"}
        with self.assertRaisesRegex(ValueError, "s3:DeleteObject"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_conditional_delete_deny(self):
        policy = valid_policy()
        policy["Statement"][0]["Condition"] = {"Bool": {"aws:SecureTransport": "false"}}
        with self.assertRaisesRegex(ValueError, "s3:DeleteObject"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_missing_delete_version_action(self):
        policy = valid_policy()
        policy["Statement"][0]["Action"] = "s3:DeleteObject"
        with self.assertRaisesRegex(ValueError, "s3:DeleteObjectVersion"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_secure_transport_policy_scoped_to_another_bucket(self):
        policy = valid_policy()
        policy["Statement"][1]["Resource"] = [
            "arn:aws:s3:::unrelated-bucket",
            "arn:aws:s3:::unrelated-bucket/*",
        ]
        with self.assertRaisesRegex(ValueError, "insecure transport"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )

    def test_rejects_insecure_transport_condition_when_true(self):
        policy = valid_policy()
        policy["Statement"][1]["Condition"]["Bool"]["aws:SecureTransport"] = "true"
        with self.assertRaisesRegex(ValueError, "insecure transport"):
            validate_bucket_policy(
                policy, "mizan-worm", "mizan/etd-panel-approval-checkpoints"
            )


if __name__ == "__main__":
    unittest.main()
