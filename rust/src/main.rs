use ethers::prelude::*;
use ethers::abi::{AbiDecode, decode, ParamType};
use ethers::types::Address;
use std::sync::Arc;
use eyre::Result;
use futures_util::{StreamExt, SinkExt};
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::protocol::Message;
use serde_json::json;

// --- Uniswap V2/Sushiswap ---
abigen!(
    UniswapV2Router,
    r#"[
        function swapExactTokensForTokens(uint amountIn, uint amountOutMin, address[] path, address to, uint deadline)
        function swapExactTokensForETH(uint amountIn, uint amountOutMin, address[] path, address to, uint deadline)
        function swapExactETHForTokens(uint amountOutMin, address[] path, address to, uint deadline)
        function swapTokensForExactTokens(uint amountOut, uint amountInMax, address[] path, address to, uint deadline)
        function swapTokensForExactETH(uint amountOut, uint amountInMax, address[] path, address to, uint deadline)
        function swapETHForExactTokens(uint amountOut, address[] path, address to, uint deadline)
        function swapExactTokensForTokensSupportingFeeOnTransferTokens(uint amountIn, uint amountOutMin, address[] path, address to, uint deadline)
        function swapExactETHForTokensSupportingFeeOnTransferTokens(uint amountOutMin, address[] path, address to, uint deadline)
        function swapExactTokensForETHSupportingFeeOnTransferTokens(uint amountIn, uint amountOutMin, address[] path, address to, uint deadline)
    ]"#,
);

// --- Uniswap V3 ---
abigen!(
    UniswapV3Router,
    "./src/abi/uniswap_v3.json"
);

// --- Balancer ---
abigen!(
    BalancerVault,
    "./src/abi/balancer_vault.json"
);

// --- Curve ---
abigen!(
    CurvePool,
    "./src/abi/curve_pool.json"
);

#[tokio::main]
async fn main() -> Result<()> {
    let ws_url = std::env::var("RUST_WS_URL")
        .unwrap_or_else(|_| "wss://arb-mainnet.g.alchemy.com/v2/ZNZtymE6picWIGHk7sw0fdHl4rRqQdhn".to_string());

    let provider = Arc::new(Provider::<Ws>::connect(ws_url).await?);
    let mut stream = provider.watch_pending_transactions().await?.stream();

    let listener = TcpListener::bind("127.0.0.1:9001").await?;
    let (tcp_stream, _) = listener.accept().await?;
    let mut ws_stream = accept_async(tcp_stream).await?;

    // --- Mainnet router addresses ---
let univ2_router: Address = "0x4752ba5Dbc23F44d87826276bF6Fd6b1C372aD24".parse()?; // Uniswap V2 (Arbitrum)
let sushiswap_router: Address = "0x1b02dA8Cb0d097eB8D57A175b88c7D8b47997506".parse()?; // Sushiswap (Arbitrum)
let univ3_router: Address = "0x68b3465833FB72A70ecDF485E0e4C7bD8665Fc45".parse()?; // Uniswap V3 (Arbitrum)
let balancer_router: Address = "0xBA12222222228d8Ba445958a75a0704d566BF2C8".parse()?; // Balancer Vault (same)
let curve_pool: Address = "0x7f90122BF0700F9E7e1F688fe926940E8839F353".parse()?; // Curve 3pool (Arbitrum)
let paraswap_router: Address = "0xDEF171Fe48CF0115B1d80b88dc8eAB59176FEe57".parse()?; // Paraswap (same)

    while let Some(tx_hash) = stream.next().await {
        if let Ok(Some(tx)) = provider.get_transaction(tx_hash).await {
            let to = match tx.to {
                Some(addr) => addr,
                None => continue,
            };
            let input = tx.input.as_ref();
            if input.len() < 4 {
                continue;
            }

            // --- Uniswap V2/Sushiswap ---
            if to == univ2_router || to == sushiswap_router {
                println!("[DEBUG] Got UniswapV2/Sushiswap tx: {:?}", tx.hash);
                if let Ok(call) = UniswapV2RouterCalls::decode(input) {
                    let (method, amount_in, path) = match call {
                        UniswapV2RouterCalls::SwapExactTokensForTokens(c) => (
                            "swapExactTokensForTokens",
                            c.amount_in,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapExactTokensForETH(c) => (
                            "swapExactTokensForETH",
                            c.amount_in,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapExactETHForTokens(c) => (
                            "swapExactETHForTokens",
                            tx.value,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapTokensForExactTokens(c) => (
                            "swapTokensForExactTokens",
                            c.amount_in_max,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapTokensForExactETH(c) => (
                            "swapTokensForExactETH",
                            c.amount_in_max,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapETHForExactTokens(c) => (
                            "swapETHForExactTokens",
                            tx.value,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapExactTokensForTokensSupportingFeeOnTransferTokens(c) => (
                            "swapExactTokensForTokensSupportingFeeOnTransferTokens",
                            c.amount_in,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapExactETHForTokensSupportingFeeOnTransferTokens(c) => (
                            "swapExactETHForTokensSupportingFeeOnTransferTokens",
                            tx.value,
                            c.path,
                        ),
                        UniswapV2RouterCalls::SwapExactTokensForETHSupportingFeeOnTransferTokens(c) => (
                            "swapExactTokensForETHSupportingFeeOnTransferTokens",
                            c.amount_in,
                            c.path,
                        ),
                    };
                    let msg = json!({
                        "dex": if to == univ2_router { "UniswapV2" } else { "Sushiswap" },
                        "method": method,
                        "amount_in": amount_in.to_string(),
                        "path": path.iter().map(|a| format!("{:?}", a)).collect::<Vec<_>>(),
                        "from": format!("{:?}", tx.from),
                        "hash": format!("{:?}", tx.hash)
                    });
                    ws_stream.send(Message::Text(msg.to_string())).await.ok();
                } else {
                    println!("[DEBUG][UniswapV2] Failed to decode: {:?}", tx.hash);
                }
            }

            // --- Uniswap V3 ---
            if to == univ3_router {
                println!("[DEBUG] Got UniswapV3 tx: {:?}", tx.hash);
                match UniswapV3RouterCalls::decode(input) {
                    Ok(decoded) => {
                        match decoded {
                            UniswapV3RouterCalls::ExactInputSingle(c) => {
                                let params = c.params;
                                let msg = json!({
                                    "dex": "UniswapV3",
                                    "method": "exactInputSingle",
                                    "token_in": format!("{:?}", params.token_in),
                                    "token_out": format!("{:?}", params.token_out),
                                    "amount_in": params.amount_in.to_string(),
                                    "from": format!("{:?}", tx.from),
                                    "hash": format!("{:?}", tx.hash)
                                });
                                ws_stream.send(Message::Text(msg.to_string())).await.ok();
                            }
                            UniswapV3RouterCalls::ExactInput(c) => {
                                let params = c.params;
                                let msg = json!({
                                    "dex": "UniswapV3",
                                    "method": "exactInput",
                                    "amount_in": params.amount_in.to_string(),
                                    "from": format!("{:?}", tx.from),
                                    "hash": format!("{:?}", tx.hash)
                                });
                                ws_stream.send(Message::Text(msg.to_string())).await.ok();
                            }
                            _ => {}
                        }
                    }
                    Err(e) => {
                        println!("[DEBUG][UniswapV3] Failed to decode: {:?} err: {:?}", tx.hash, e);
                    }
                }
            }

            // --- Balancer ---
            if to == balancer_router {
                println!("[DEBUG] Got Balancer tx: {:?}", tx.hash);
                match BalancerVaultCalls::decode(input) {
                    Ok(decoded) => {
                        match decoded {
                            BalancerVaultCalls::Swap(c) => {
                                let single = c.single_swap;
                                let msg = json!({
                                    "dex": "Balancer",
                                    "method": "swap",
                                    "pool_id": format!("{:?}", single.pool_id),
                                    "asset_in": format!("{:?}", single.asset_in),
                                    "asset_out": format!("{:?}", single.asset_out),
                                    "amount": single.amount.to_string(),
                                    "from": format!("{:?}", tx.from),
                                    "hash": format!("{:?}", tx.hash)
                                });
                                ws_stream.send(Message::Text(msg.to_string())).await.ok();
                            }
                            _ => {}
                        }
                    }
                    Err(e) => {
                        println!("[DEBUG][Balancer] Failed to decode: {:?} err: {:?}", tx.hash, e);
                    }
                }
            }

            // --- Curve ---
            if to == curve_pool {
                println!("[DEBUG] Got Curve tx: {:?}", tx.hash);
                match CurvePoolCalls::decode(input) {
                    Ok(decoded) => {
                        match decoded {
                            CurvePoolCalls::Exchange(c) => {
                                let msg = json!({
                                    "dex": "Curve",
                                    "method": "exchange",
                                    "i": c.i,
                                    "j": c.j,
                                    "dx": c.dx.to_string(),
                                    "min_dy": c.min_dy.to_string(),
                                    "from": format!("{:?}", tx.from),
                                    "hash": format!("{:?}", tx.hash)
                                });
                                ws_stream.send(Message::Text(msg.to_string())).await.ok();
                            }
                            CurvePoolCalls::ExchangeUnderlying(c) => {
                                let msg = json!({
                                    "dex": "Curve",
                                    "method": "exchange_underlying",
                                    "i": c.i,
                                    "j": c.j,
                                    "dx": c.dx.to_string(),
                                    "min_dy": c.min_dy.to_string(),
                                    "from": format!("{:?}", tx.from),
                                    "hash": format!("{:?}", tx.hash)
                                });
                                ws_stream.send(Message::Text(msg.to_string())).await.ok();
                            }
                            _ => {}
                        }
                    }
                    Err(e) => {
                        println!("[DEBUG][Curve] Failed to decode: {:?} err: {:?}", tx.hash, e);
                    }
                }
            }

            // --- Paraswap manual decoding ---
            if to == paraswap_router {
                println!("[DEBUG] Got Paraswap tx: {:?}", tx.hash);
                let selector = &input[0..4];
                // Paraswap swap selector = 0x54e3f31b
                if selector == [0x54, 0xe3, 0xf3, 0x1b] {
                    let param_types = vec![
                        ParamType::Address,
                        ParamType::Address,
                        ParamType::Uint(256),
                        ParamType::Uint(256),
                        ParamType::Array(Box::new(ParamType::Address)),
                        ParamType::Array(Box::new(ParamType::Bytes)),
                        ParamType::Array(Box::new(ParamType::Uint(256))),
                        ParamType::Array(Box::new(ParamType::Uint(256))),
                        ParamType::Address,
                        ParamType::Address,
                        ParamType::Uint(256),
                        ParamType::Bytes,
                    ];
                    match decode(&param_types, &input[4..]) {
                        Ok(decoded) => {
                            let msg = json!({
                                "dex": "Paraswap",
                                "method": "swap",
                                "from_token": format!("{:?}", decoded[0]),
                                "to_token": format!("{:?}", decoded[1]),
                                "from_amount": decoded[2].to_string(),
                                "to_amount": decoded[3].to_string(),
                                "from": format!("{:?}", tx.from),
                                "hash": format!("{:?}", tx.hash)
                            });
                            ws_stream.send(Message::Text(msg.to_string())).await.ok();
                        }
                        Err(e) => {
                            println!("[DEBUG][Paraswap] Failed to decode: {:?} err: {:?}", tx.hash, e);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
