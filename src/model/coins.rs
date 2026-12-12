//! The coins the app knows: a list bundled with it (nothing is fetched to build it). A coin is
//! identified by its CoinGecko id, which is what is stored, shown and asked for; ids are not
//! ticker symbols (several coins share a symbol).

/// `(symbol, name, CoinGecko id)`, roughly by size.
pub const COINS: &[(&str, &str, &str)] = &[
    ("BTC", "Bitcoin", "bitcoin"),
    ("ETH", "Ethereum", "ethereum"),
    ("USDT", "Tether", "tether"),
    ("XRP", "XRP", "ripple"),
    ("BNB", "BNB", "binancecoin"),
    ("SOL", "Solana", "solana"),
    ("USDC", "USD Coin", "usd-coin"),
    ("DOGE", "Dogecoin", "dogecoin"),
    ("ADA", "Cardano", "cardano"),
    ("TRX", "TRON", "tron"),
    ("AVAX", "Avalanche", "avalanche-2"),
    ("LINK", "Chainlink", "chainlink"),
    ("XLM", "Stellar", "stellar"),
    ("SUI", "Sui", "sui"),
    ("TON", "Toncoin", "the-open-network"),
    ("SHIB", "Shiba Inu", "shiba-inu"),
    ("DOT", "Polkadot", "polkadot"),
    ("LTC", "Litecoin", "litecoin"),
    ("BCH", "Bitcoin Cash", "bitcoin-cash"),
    ("UNI", "Uniswap", "uniswap"),
    ("NEAR", "NEAR Protocol", "near"),
    ("XMR", "Monero", "monero"),
    ("ETC", "Ethereum Classic", "ethereum-classic"),
    ("ATOM", "Cosmos", "cosmos"),
    ("FIL", "Filecoin", "filecoin"),
    ("ALGO", "Algorand", "algorand"),
    ("AAVE", "Aave", "aave"),
    ("DAI", "Dai", "dai"),
    ("MATIC", "Polygon", "matic-network"),
    ("ZEC", "Zcash", "zcash"),
];

/// A coin of the list by its CoinGecko id: `(symbol, name)`.
pub fn coin(id: &str) -> Option<(&'static str, &'static str)> {
    COINS.iter().find(|(_, _, i)| *i == id).map(|(s, n, _)| (*s, *n))
}

/// How the picker lists a coin: `Bitcoin · BTC · bitcoin` (the id last, as stored and sent).
pub fn picker_label(id: &str) -> String {
    match coin(id) {
        Some((symbol, name)) => format!("{name} \u{b7} {symbol} \u{b7} {id}"),
        None => id.to_owned(),
    }
}
