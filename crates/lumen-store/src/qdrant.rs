use std::time::Duration;

use futures::future::BoxFuture;
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::vector::{Scored, VectorIndex, Vectors};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct QdrantParams {
    pub m: usize,
    pub ef_construct: usize,
    pub ef: usize,
    pub int8: bool,
}

impl Default for QdrantParams {
    fn default() -> Self {
        Self {
            m: 16,
            ef_construct: 100,
            ef: 128,
            int8: false,
        }
    }
}

pub struct QdrantIndex {
    client: reqwest::Client,
    base: String,
    collection: String,
    params: QdrantParams,
}

fn up(e: impl std::fmt::Display) -> Error {
    Error::Upstream(format!("qdrant: {e}"))
}

impl QdrantIndex {
    pub async fn create(
        base: &str,
        collection: &str,
        dim: usize,
        params: QdrantParams,
    ) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(up)?;
        let me = Self {
            client,
            base: base.trim_end_matches('/').to_string(),
            collection: collection.to_string(),
            params,
        };
        let exists = me
            .client
            .get(me.url(""))
            .send()
            .await
            .map_err(up)?
            .status()
            .is_success();
        if !exists {
            let mut body = json!({
                "vectors": { "size": dim, "distance": "Cosine" },
                "hnsw_config": { "m": params.m, "ef_construct": params.ef_construct }
            });
            if params.int8 {
                body["quantization_config"] =
                    json!({ "scalar": { "type": "int8", "always_ram": true } });
            }
            me.call(me.client.put(me.url("")).json(&body)).await?;
        }
        Ok(me)
    }

    fn url(&self, path: &str) -> String {
        format!("{}/collections/{}{}", self.base, self.collection, path)
    }

    async fn call(&self, request: reqwest::RequestBuilder) -> Result<Value> {
        let response = request.send().await.map_err(up)?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(up(format!("HTTP {status}: {body}")));
        }
        Ok(body)
    }

    pub async fn drop_collection(&self) -> Result<()> {
        self.call(self.client.delete(self.url("")))
            .await
            .map(|_| ())
    }
}

impl VectorIndex for QdrantIndex {
    fn backend(&self) -> &'static str {
        "qdrant"
    }

    fn upsert<'a>(&'a self, items: &'a [(u64, Vec<f32>)]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            for batch in items.chunks(256) {
                let points: Vec<Value> = batch
                    .iter()
                    .map(|(id, v)| json!({ "id": id, "vector": v }))
                    .collect();
                self.call(
                    self.client
                        .put(self.url("/points?wait=true"))
                        .json(&json!({ "points": points })),
                )
                .await?;
            }
            Ok(())
        })
    }

    fn delete<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if ids.is_empty() {
                return Ok(());
            }
            self.call(
                self.client
                    .post(self.url("/points/delete?wait=true"))
                    .json(&json!({ "points": ids })),
            )
            .await
            .map(|_| ())
        })
    }

    fn search<'a>(&'a self, query: &'a [f32], k: usize) -> BoxFuture<'a, Result<Scored>> {
        Box::pin(async move {
            if k == 0 {
                return Ok(Vec::new());
            }
            let body = json!({ "query": query, "limit": k, "params": { "hnsw_ef": self.params.ef.max(k) } });
            let value = self
                .call(self.client.post(self.url("/points/query")).json(&body))
                .await?;
            let points = value["result"]["points"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            Ok(points
                .iter()
                .filter_map(|p| Some((p["id"].as_u64()?, p["score"].as_f64()? as f32)))
                .collect())
        })
    }

    fn len(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async move {
            let value = self
                .call(
                    self.client
                        .post(self.url("/points/count"))
                        .json(&json!({ "exact": true })),
                )
                .await?;
            Ok(value["result"]["count"].as_u64().unwrap_or(0) as usize)
        })
    }

    fn holds<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            let body = json!({ "ids": ids, "with_vector": false, "with_payload": false });
            let value = self
                .call(self.client.post(self.url("/points")).json(&body))
                .await?;
            Ok(value["result"].as_array().map_or(0, Vec::len) == ids.len())
        })
    }

    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>> {
        Box::pin(async move {
            let mut out = Vec::new();
            let mut offset = Value::Null;
            loop {
                let body = json!({ "limit": 512, "with_vector": true, "with_payload": false, "offset": offset });
                let value = self
                    .call(self.client.post(self.url("/points/scroll")).json(&body))
                    .await?;
                for p in value["result"]["points"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                {
                    let Some(id) = p["id"].as_u64() else { continue };
                    let v = p["vector"].as_array().map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_f64())
                            .map(|x| x as f32)
                            .collect()
                    });
                    out.extend(v.map(|v| (id, v)));
                }
                offset = value["result"]["next_page_offset"].clone();
                if offset.is_null() || out.len() >= limit {
                    out.truncate(limit);
                    return Ok(out);
                }
            }
        })
    }
}
