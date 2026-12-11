// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
// Ethereum wallet bridge: finds wallets through EIP-6963 (and window.ethereum when none announce
// themselves), connects one, and asks it to sign a message or send a transaction. The app builds
// the messages and transactions and checks the signatures.
//
// Each wallet call times out after 120 seconds, because a popup closed without an answer can leave
// its promise pending forever.
(() => {
  "use strict";

  const TIMEOUT_MS = 120_000;
  const wallets = new Map(); // name -> EIP-1193 provider
  let current = null; // { provider, address, name }

  window.addEventListener("eip6963:announceProvider", (event) => {
    const detail = event.detail || {};
    if (detail.info && detail.provider) wallets.set(detail.info.name, detail.provider);
  });
  window.dispatchEvent(new Event("eip6963:requestProvider"));

  function timed(promise, what) {
    return Promise.race([
      promise,
      new Promise((_, reject) => setTimeout(() => reject(new Error(what + " got no answer from the wallet")), TIMEOUT_MS)),
    ]);
  }

  function request(method, params) {
    if (!current) throw new Error("No wallet is connected");
    return timed(current.provider.request({ method, params }), method);
  }

  function hex(bytes) {
    return "0x" + Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  }

  window.quotetradeWallet = {
    // Names of the announced wallets, or "Injected wallet" when only window.ethereum exists.
    list() {
      const names = Array.from(wallets.keys());
      if (names.length === 0 && window.ethereum) names.push("Injected wallet");
      return names;
    },

    // Connects `name` (or the first wallet found) and returns its address and name.
    async connect(name) {
      let provider = (name && wallets.get(name)) || wallets.values().next().value;
      let label = provider ? Array.from(wallets.entries()).find(([, p]) => p === provider)[0] : "Injected wallet";
      if (!provider) provider = window.ethereum;
      if (!provider) throw new Error("No Ethereum wallet was found in this browser");
      const accounts = await timed(provider.request({ method: "eth_requestAccounts" }), "Connecting");
      if (!accounts || !accounts[0]) throw new Error("The wallet gave no account");
      current = { provider, address: accounts[0], name: label };
      return { address: accounts[0], name: label };
    },

    disconnect() {
      current = null;
    },

    // personal_sign of `message` (bytes), as the connected address; returns the 65-byte signature
    // as hex.
    async signMessage(message) {
      return request("personal_sign", [hex(message), current.address]);
    },

    // The wallet's chain id, as a number.
    async chainId() {
      return parseInt(await request("eth_chainId", []), 16);
    },

    // Asks the wallet to switch to `chainId` (a number).
    async switchChain(chainId) {
      await request("wallet_switchEthereumChain", [{ chainId: "0x" + chainId.toString(16) }]);
    },

    // Sends `data` (bytes) to `to` from the connected address; returns the transaction hash.
    async sendTransaction(to, data) {
      return request("eth_sendTransaction", [{ from: current.address, to, data: hex(data), value: "0x0" }]);
    },
  };
})();
