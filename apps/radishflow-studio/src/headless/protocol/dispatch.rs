//! Resolve both commands from one schema table before reading project or cache data.
use super::{execute, plan, query_basic, read_request, version, wire::*};
use crate::headless::{
    equipment::{linked_rating, rating},
    flowsheet::{composition, equation, mixed, pr76, simultaneous, single_phase},
    planned::{self, PlanProtocol},
    project::variables,
    recycle::{mixed_recycle, serial, single_phase_recycle},
    results::balance,
};
use std::path::Path;

type Handler = fn(&Path, &[u8], &mut Response) -> Result<(), Failure>;

struct Route {
    query: Handler,
    execute: Option<Handler>,
}

impl Route {
    fn both(query: Handler, execute: Handler) -> Self {
        Self {
            query,
            execute: Some(execute),
        }
    }

    fn planned<P: PlanProtocol>() -> Self {
        Self::both(planned::query_file::<P>, planned::execute_file::<P>)
    }
}

fn route(schema: u32) -> Option<Route> {
    Some(match schema {
        version::BASIC => Route::both(query_basic, execute::basic),
        plan::Plan::VERSION => Route::planned::<plan::Plan>(),
        simultaneous::Plan::VERSION => Route::planned::<simultaneous::Plan>(),
        equation::Plan::VERSION => Route::planned::<equation::Plan>(),
        mixed::Plan::VERSION => Route::planned::<mixed::Plan>(),
        version::VARIABLES => Route {
            query: variables::query_file,
            execute: None,
        },
        version::MIXED_RECYCLE => {
            Route::both(mixed_recycle::query_file, mixed_recycle::execute_file)
        }
        composition::Plan::VERSION => Route::planned::<composition::Plan>(),
        single_phase::Plan::VERSION => Route::planned::<single_phase::Plan>(),
        single_phase_recycle::Plan::VERSION => Route::planned::<single_phase_recycle::Plan>(),
        version::RATING => Route::both(rating::query_file, rating::execute_file),
        version::LINKED_RATING => {
            Route::both(linked_rating::query_file, linked_rating::execute_file)
        }
        version::SERIAL_RECYCLE => Route::both(serial::query_file, serial::execute_file),
        balance::Plan::VERSION => Route::planned::<balance::Plan>(),
        version::PR76 => Route::both(pr76::query_file, pr76::execute_file),
        _ => return None,
    })
}

pub(super) fn query_file(path: &Path, response: &mut Response) -> Result<(), Failure> {
    let (schema, bytes) = read_request(path)?;
    let route = route(schema).ok_or_else(|| {
        Failure::new(
            Stage::Request,
            Code::UnsupportedVersion,
            "query requires schema_version 3 through 17",
        )
    })?;
    response.schema_version = schema;
    (route.query)(path, &bytes, response)
}

pub(in crate::headless) fn execute_file(
    path: &Path,
    response: &mut Response,
) -> Result<(), Failure> {
    let (schema, bytes) = read_request(path)?;
    let execute = route(schema)
        .and_then(|route| route.execute)
        .ok_or_else(|| {
            Failure::new(
                Stage::Request,
                Code::UnsupportedVersion,
                "execute requires schema_version 3 through 7 or 9 through 17",
            )
        })?;
    response.schema_version = schema;
    execute(path, &bytes, response)
}
