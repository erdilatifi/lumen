use lumen_core::Result;
use lumen_core::types::Collection;

use crate::engine::{Engine, IndexHandle};

impl Engine {
    pub async fn forget_removed(&self, collection: &Collection) -> Result<()> {
        for info in self.store.indexes(&collection.id)? {
            if self.store.removed_chunks(&info.id)?.is_empty() {
                continue;
            }
            let _lock = self.lock_index(&info.id, &|_, _| {}).await?;
            let index = self.index(&info.id).await?;
            let cleared = self.clear_removed(&index).await;
            index.keyword.release();
            if cleared? {
                self.refresh_index(&info.id).await?;
            }
        }
        Ok(())
    }

    async fn clear_removed(&self, index: &IndexHandle) -> Result<bool> {
        let mut cleared = false;
        for (document, chunks) in self.store.removed_chunks(&index.info.id)? {
            let Some(&first) = chunks.first() else {
                continue;
            };
            if index.keyword.has_chunk(first)? {
                index.vector.delete(&chunks).await?;
                index.keyword.replace_document(&document, &[])?;
                cleared = true;
            }
        }
        if cleared {
            index.keyword.commit()?;
        }
        Ok(cleared)
    }
}
