use freya::prelude::*;
use freya::query::QueryStateData;
use freya::router::RouterContext;

use crate::Route;
use crate::components::{
    AssetImage, Button, Icon, IconType, centered_spinner, use_create_instance_modal,
};
use crate::hooks::{use_active_cluster_id, use_clusters};
use crate::theme::{colors, rounded, text_size};
use crate::ui;
use crate::utils::home_cluster;

#[derive(PartialEq)]
pub struct Home;

impl Component for Home {
    fn render(&self) -> impl IntoElement {
        let clusters_query = use_clusters();
        let mut active_id = use_active_cluster_id();
        let create_modal = use_create_instance_modal();

        let state = clusters_query.read();
        let target_cluster = match &*state.state() {
            QueryStateData::Settled { res: Ok(list), .. } => {
                home_cluster(list, *active_id.peek()).map(|c| c.id)
            }
            _ => None,
        };
        let is_empty = matches!(
            &*state.state(),
            QueryStateData::Settled { res: Ok(list), .. } if list.is_empty()
        );
        drop(state);

        use_side_effect_with_deps(&target_cluster, move |target| {
            if let Some(cluster_id) = *target {
                active_id.set(Some(cluster_id));
                let _ = RouterContext::get().replace(Route::ClusterOverview { cluster_id });
            }
        });

        if target_cluster.is_some() || !is_empty {
            return rect()
                .width(Size::fill())
                .height(Size::fill())
                .center()
                .child(centered_spinner("Loading profiles..."))
                .into_element();
        }

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .padding(Gaps::new_all(32.))
            .child(
                rect()
                    .vertical()
                    .width(Size::px(500.))
                    .padding(Gaps::new_all(28.))
                    .spacing(16.)
                    .corner_radius(rounded(18.))
                    .background(ui::glass_surface())
                    .border(ui::border_all_color(1., ui::glass_border_color()))
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(12.)
                            .child(AssetImage::new("modula-logo.png", 36.))
                            .child(
                                rect()
                                    .vertical()
                                    .spacing(2.)
                                    .child(
                                        label()
                                            .text("Welcome to Modula Launcher")
                                            .font_size(text_size(20.))
                                            .font_weight(FontWeight::BOLD)
                                            .color(colors::fg_primary()),
                                    )
                                    .child(
                                        label()
                                            .text("Create your first Minecraft profile or install a curated modpack to begin.")
                                            .font_size(text_size(12.5))
                                            .max_lines(2)
                                            .color(colors::fg_secondary()),
                                    ),
                            ),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .content(Content::Flex)
                            .spacing(10.)
                            .child(
                                Button::new()
                                    .primary()
                                    .width(Size::flex(1.))
                                    .child(Icon::new(IconType::Plus).size(16.))
                                    .text("Create Profile")
                                    .on_press(move |_| {
                                        if let Some(mut modal) = create_modal {
                                            modal.set(true);
                                        } else {
                                            let _ = RouterContext::get().push(Route::Clusters {});
                                        }
                                    }),
                            )
                            .child(
                                Button::new()
                                    .secondary()
                                    .width(Size::flex(1.))
                                    .child(Icon::new(IconType::DotsGrid).size(16.))
                                    .text("Discover Packs")
                                    .on_press(|_| {
                                        let _ = RouterContext::get().push(Route::Clusters {});
                                    }),
                            ),
                    ),
            )
            .into_element()
    }
}
