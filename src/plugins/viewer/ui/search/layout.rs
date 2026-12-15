//! Keep the modal and field mounted so filtering doesn't rebuild the editor.
use super::*;
use crate::plugins::viewer::ui::tools::{ACCENT, panel};
use bevy::{
    feathers::{
        controls::{ButtonVariant, FeathersButton, FeathersScrollbar, ScrollbarGutter},
        display::label,
    },
    input_focus::tab_navigation::TabIndex,
    ui_widgets::{Activate, Button, ControlOrientation, Scrollbar},
};

#[derive(Component, Clone, Default)]
pub(super) struct Close;

#[derive(Message, Clone, Copy)]
pub(super) enum Click {
    Close,
    Tab(SearchTab),
    Row(Entity),
}

type Target<'a> = (&'a Node, Option<&'a SearchTab>, Has<Close>);

fn activate(
    event: On<Activate>,
    mut clicks: MessageWriter<Click>,
    targets: Query<Target, Without<bevy::ui::InteractionDisabled>>,
) {
    if let Ok((node, tab, close)) = targets.get(event.entity)
        && node.display != Display::None
    {
        clicks.write(if close {
            Click::Close
        } else if let Some(tab) = tab {
            Click::Tab(*tab)
        } else {
            Click::Row(event.entity)
        });
    }
}

fn tab(tab: SearchTab) -> impl Scene {
    let caption = Caption::Tab(tab);
    bsn! {
        @FeathersButton { @caption:bsn! { @label("") caption Pickable::IGNORE } }
        tab
        TabIndex(-1)
        Node {min_height:px(34),padding:UiRect::horizontal(px(12))}
        on(activate)
    }
}

pub(super) fn setup(mut commands: Commands) {
    let field = editor();
    let close = Caption::Close;
    let guide = Caption::Guide;
    commands.spawn_scene(bsn! {
        SearchPanel
        GlobalZIndex(100)
        Visibility::Hidden
        Node {position_type:PositionType::Absolute,width:percent(100),height:percent(100),
            align_items:AlignItems::Center,justify_content:JustifyContent::Center}
        BackgroundColor(Color::srgba(0.02,0.03,0.06,0.82))
        Children [
            @panel()
            Pickable::default()
            Node {width:percent(90),height:percent(86),max_width:px(840),max_height:px(760),
                padding:UiRect::all(px(18)),align_items:AlignItems::Stretch,row_gap:px(10)}
            Children [
                Node {column_gap:px(6),row_gap:px(4),flex_wrap:FlexWrap::Wrap,align_items:AlignItems::Center,flex_shrink:0.}
                Children [
                    @tab(SearchTab::Models)
                    --
                    @tab(SearchTab::Packages)
                    --
                    @tab(SearchTab::Libraries)
                    --
                    @FeathersButton { @caption:bsn! { @label("") close Pickable::IGNORE } }
                    Close TabIndex(-1)
                    Node {min_height:px(34),margin:UiRect::left(Val::Auto)}
                    on(activate)
                ]
                --
                @label("") SearchTitle
                TextColor(ACCENT)
                TextFont {font_size:FontSize::Px(15.)}
                Node {flex_shrink:0.}
                --
                @field
                --
                ScrollbarGutter(px(14))
                Node {flex_grow:1.,min_height:px(0),flex_direction:FlexDirection::Column,
                    padding:UiRect::right(px(14))}
                Children [
                    @packages::header()
                    --
                    #results
                    SearchResultsContainer
                    ScrollPosition::default()
                    Node {flex_grow:1.,min_height:px(0),flex_direction:FlexDirection::Column,
                        row_gap:px(ROW_GAP),overflow:Overflow::scroll_y()}
                    --
                    @FeathersScrollbar {
                        @target: #results,
                        @orientation: {ControlOrientation::Vertical},
                        @auto_hide: true
                    }
                    Scrollbar {min_thumb_length:24.}
                    Node {position_type:PositionType::Absolute,right:px(0),top:px(0),
                        bottom:px(0),width:px(10)}
                ]
                --
                @label("") guide
                TextFont {font_size:FontSize::Px(13.)}
                Node {flex_shrink:0.}
            ]
        ]
    });
}

pub(super) fn update_tabs(
    mode: Res<ViewerMode>,
    search: Res<SearchState>,
    mut tabs: Query<(&SearchTab, &mut Node, &mut ButtonVariant)>,
    header: Single<&mut Node, (With<packages::Header>, Without<SearchTab>)>,
) {
    if search.open && (search.is_changed() || mode.is_changed()) {
        header
            .into_inner()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(row_display(
                *mode == ViewerMode::SingleModel && search.tab != SearchTab::Models,
            ));
        for (tab, node, mut variant) in &mut tabs {
            node.map_unchanged(|n| &mut n.display)
                .set_if_neq(row_display(*mode == ViewerMode::SingleModel));
            variant.set_if_neq(if *tab == search.tab {
                ButtonVariant::Primary
            } else {
                ButtonVariant::default()
            });
        }
    }
}

pub(super) fn row_base(display: Display, height: f32) -> impl Scene {
    bsn! {
        Button
        Node {display:display,width:percent(100),min_height:px(height),
            align_items:AlignItems::Center,padding:UiRect::axes(px(12),px(5)),
            flex_shrink:0.,border_radius:BorderRadius::all(px(5))}
        BackgroundColor(Color::srgb_u8(34,39,50))
        Pickable::default()
        on(activate)
    }
}

pub(super) fn row(caption: Caption, display: Display) -> impl Scene {
    bsn! {
        @row_base(display, ROW_HEIGHT)
        Children [
            @label("") caption
            TextFont {font_size:FontSize::Px(14.)}
            Pickable::IGNORE
        ]
    }
}
