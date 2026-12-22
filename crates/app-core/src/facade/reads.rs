//! The read models a shell asks for, and the widgets that show two of them.
use super::Core;
use crate::{
    read_models::{
        schedule::{self, ScheduleQuerySnapshot},
        ReadModelError,
    },
    widgets::{self, WidgetPort, WidgetRoute},
};
use app_rules::{
    finder::{
        ClashGroups, ClashGroupsRequest, FinderPage, FinderRequest, RequiredCourses,
        RequiredCoursesRequest,
    },
    views::{query::WorkspaceQuery, widgets::WidgetDestination},
};
use std::sync::Arc;

impl Core {
    /// Evaluate a page's related queries against one coherent database snapshot.
    pub fn schedule_query(
        &self,
        queries: Vec<WorkspaceQuery>,
    ) -> Result<ScheduleQuerySnapshot, ReadModelError> {
        schedule::answer(&self.store, queries)
    }

    pub fn finder_query(&self, request: FinderRequest) -> Result<FinderPage, ReadModelError> {
        self.finder.query(&self.store, request)
    }

    /// A department's required courses against the plan of the year on screen.
    pub fn required_courses(
        &self,
        request: RequiredCoursesRequest,
    ) -> Result<RequiredCourses, ReadModelError> {
        self.finder.required(&self.store, request)
    }

    /// The clashes of the year on screen, with the ways out of each.
    pub fn clash_groups(&self, request: ClashGroupsRequest) -> Result<ClashGroups, ReadModelError> {
        self.finder.clash_groups(&self.store, request)
    }

    /// Builds the course finder for the quarter the planner opens on, which
    /// the first search would otherwise wait for. A shell that shows the
    /// finder calls it once its first page has rendered; a search that comes
    /// in while it runs waits for this build, not its own.
    pub fn prepare_finder(&self) -> Result<(), ReadModelError> {
        self.finder.prepare(&self.store)
    }

    pub fn attach_widgets(&self, port: Arc<dyn WidgetPort>, render_boundaries: bool) {
        self.widgets.attach(port, render_boundaries);
    }

    pub fn refresh_widgets(&self) {
        self.widgets.refresh();
    }

    pub fn widget_route(
        &self,
        destination: WidgetDestination,
    ) -> Result<WidgetRoute, ReadModelError> {
        widgets::route(&self.store, destination)
    }
}
