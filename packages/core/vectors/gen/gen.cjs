// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
// Makes vectors/node.json: what viem's personal_sign and Node's own HMAC give for the inputs
// below, for tests/conformance. Run from this directory with viem on NODE_PATH:
//
//   NODE_PATH=/path/to/node_modules node gen.cjs > ../node.json
//
// The keys are keccak256 of labels: never a real wallet.

const { createHmac } = require("node:crypto");
const { keccak256, toBytes } = require("viem");
const { privateKeyToAccount } = require("viem/accounts");

async function main() {
  const labels = ["df-quotetrade-core wallet", "df-quotetrade-core second wallet"];
  const challenges = [
    "Sign auth token: 1793793600000-4f2a9c",
    "Sign auth token: 0",
    "Sign auth token: a much longer challenge, with punctuation: ;/?&=+ and an ümlaut",
  ];
  const personal = [];
  for (const label of labels) {
    const key = keccak256(toBytes(label));
    const account = privateKeyToAccount(key);
    for (const message of challenges) {
      personal.push({ label, address: account.address, message, signature: await account.signMessage({ message }) });
    }
  }
  const payloads = [
    "",
    "{}",
    '{"symbol":"BTC","side":"BUY","type":"MARKET","quantity":"0.001","timestamp":1793793600000,"nonce":1793793600000}',
    "symbol=BTC%2FUSD&orderId=12345&timestamp=1793793600000&recvWindow=5000",
    'apiManaged=true&limit=50{"apiManaged":true}',
  ];
  const secrets = ["docs-test-secret", "4f2a9c1e0b7d6a5f4e3d2c1b0a9f8e7d6c5b4a39281706f5e4d3c2b1a0f9e8d7"];
  const hmac = [];
  for (const algorithm of ["sha256", "sha512"]) {
    for (const secret of secrets) {
      for (const payload of payloads) {
        hmac.push({ algorithm, secret, payload, signature: createHmac(algorithm, secret).update(payload).digest("hex") });
      }
    }
  }
  const viem = require("viem/package.json").version;
  process.stdout.write(JSON.stringify({ made_by: `vectors/gen/gen.cjs, viem ${viem}, node ${process.version}`, personal, hmac }, null, 2) + "\n");
}

main();
