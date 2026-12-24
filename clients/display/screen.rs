// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! A headless Settings controller. Drive refresh from the display client's change
//! stream. No UI timer is needed just to compute the confirmation countdown.
use super::{DisplayClient, Operation, OutputModel, State};
use lawn_toolkit::base::dbus::{Error, Reply};
#[derive(Default)]
pub struct Screen {
    state: State,
    outputs: OutputModel,
    loaded: bool,
    error: String,
}
impl Screen {
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn outputs(&self) -> &OutputModel {
        &self.outputs
    }
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    pub fn error(&self) -> &str {
        &self.error
    }
    pub fn available(&self) -> bool {
        self.state.available()
    }
    pub fn pending_confirmation(&self) -> bool {
        !self.state.preview_token.is_empty()
    }
    pub fn can_apply(&self) -> bool {
        self.available() && !self.pending_confirmation() && self.outputs.dirty()
    }
    pub fn discard(&mut self) {
        self.outputs.discard();
        self.error.clear();
    }
    pub fn update(&mut self, next: State) {
        let topology_changed = self.available()
            && (self.state.instance_id != next.instance_id
                || self.state.topology_generation != next.topology_generation);
        if topology_changed || !self.outputs.dirty() || !next.preview_token.is_empty() {
            self.outputs.set_state(&next)
        }
        if topology_changed {
            self.error =
                lawn_framework_common::tr("Displays changed. The previous draft was discarded.")
        }
        if !next.available() {
            self.error = lawn_framework_common::tr("The display service is unavailable.")
        }
        self.loaded = true;
        self.state = next;
    }
    pub async fn refresh(&mut self, client: &DisplayClient) -> Reply<()> {
        match client.state().await {
            Ok(next) => {
                self.update(next);
                Ok(())
            }
            Err(e) => {
                self.update(State::default());
                Err(e)
            }
        }
    }
    /// Apply a user edit immediately. The exclusive borrow covers the busy
    /// interval; a second edit cannot race an outstanding configuration.
    pub async fn edit(
        &mut self,
        client: &mut DisplayClient,
        change: impl FnOnce(&mut OutputModel),
    ) -> Reply<Option<Operation>> {
        if self.pending_confirmation() {
            return Err(Error {
                name: "org.cutefish.DisplayConfig.Busy".into(),
                message: "A preview awaits confirmation.".into(),
            });
        }
        change(&mut self.outputs);
        if !self.can_apply() {
            return Ok(None);
        }
        let op = client
            .apply(
                &self.state,
                &self.outputs.requests(),
                self.outputs.primary(),
                &self.outputs.placements(),
                &self.outputs.mirror_groups(),
                self.outputs.needs_confirmation(),
            )
            .await;
        match op {
            Ok(op) => {
                self.error = if op.succeeded && !op.degraded {
                    String::new()
                } else {
                    op.message.clone()
                };
                let state = client.state().await?;
                self.outputs.set_state(&state);
                self.update(state);
                Ok(Some(op))
            }
            Err(e) => {
                self.error = e.message.clone();
                Err(e)
            }
        }
    }
    pub async fn keep(&self, client: &DisplayClient) -> Reply<()> {
        if self.pending_confirmation() {
            client.confirm(&self.state.preview_token).await
        } else {
            Ok(())
        }
    }
    pub async fn revert(&self, client: &DisplayClient) -> Reply<()> {
        if self.pending_confirmation() {
            client.revert(&self.state.preview_token).await
        } else {
            Ok(())
        }
    }
}
