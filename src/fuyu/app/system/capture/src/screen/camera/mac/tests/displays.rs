use super::*;

#[test]
fn pictures_of_several_displays_are_finished_side_by_side() {
    let patience = Patience::new();
    let (active, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let gathered = patience.gather(vec![told(Some(1)), told(Some(2))], deadline, |_, answer| {
        peak.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(5);
        while peak.load(Ordering::SeqCst) < 2 && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
        active.fetch_sub(1, Ordering::SeqCst);
        Ok(answer * 10)
    });
    assert_eq!(gathered, [Ok(10), Ok(20)]);
    assert_eq!(peak.load(Ordering::SeqCst), 2);

    let here = thread::current().id();
    let alone = patience.gather(vec![told(Some(1))], deadline, |_, _| Ok(thread::current().id()));
    assert_eq!(alone, [Ok(here)]);
    let none = patience.gather(Vec::<Told>::new(), deadline, |_, answer| Ok(answer));
    assert!(none.is_empty());
}

fn two_plans() -> Vec<compose::RegionPlan> {
    let displays = [
        display(1, rect(0, 0, 4, 2), 1.0),
        display(2, rect(4, 0, 2, 2), 1.0),
        display(3, rect(6, 0, 3, 2), 1.0),
    ];
    let across = compose::plan_region(rect(0, 0, 6, 2), &displays[..2]).unwrap();
    let alone = compose::plan_region(displays[2].bounds, &displays[2..]).unwrap();
    assert_eq!((across.slices.len(), alone.slices.len()), (2, 1));
    vec![across, alone]
}

#[test]
fn one_failed_display_leaves_the_pictures_of_the_others_where_they_belong() {
    let plans = two_plans();
    let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
    let unasked = |_: &compose::RegionPlan| panic!("the older interface is not wanted");
    let all = vec![Ok(solid(4, 2, red)), Ok(solid(2, 2, green)), Ok(solid(3, 2, blue))];
    let taken = finish_plans(&plans, Ok(all), unasked);
    let across = taken[0].as_ref().unwrap();
    assert_eq!((across.width, across.height), (6, 2));
    assert_eq!((&across.rgba[..4], &across.rgba[16..20]), (&red[..], &green[..]));
    assert_eq!(taken[1], Ok(solid(3, 2, blue)));

    let gone = || Err(Missed::Failed(Error::failed("no such display")));
    let one_gone = vec![gone(), Ok(solid(2, 2, green)), Ok(solid(3, 2, blue))];
    let taken = finish_plans(&plans, Ok(one_gone), unasked);
    assert_eq!(taken[0].as_ref().unwrap_err().message, "no such display");
    assert_eq!(taken[1], Ok(solid(3, 2, blue)));

    let quiet = vec![Ok(solid(4, 2, red)), Ok(solid(2, 2, green)), Err(Missed::Silent)];
    let taken = finish_plans(&plans, Ok(quiet), unasked);
    assert!(taken[0].is_ok());
    assert_eq!(taken[1].as_ref().unwrap_err().code, Code::Timeout);

    let taken = finish_plans(&plans, Err(Missed::Silent), unasked);
    assert!(taken.iter().all(|one| one.as_ref().unwrap_err().code == Code::Timeout));
}

#[test]
fn without_the_capture_service_each_display_goes_through_the_older_interface() {
    let plans = two_plans();
    let asked = std::cell::RefCell::new(Vec::new());
    let older = |plan: &compose::RegionPlan| {
        asked.borrow_mut().push(plan.slices.len());
        let slices = plan.slices.iter();
        Ok(slices.map(|slice| solid(slice.target_pixels.0, slice.target_pixels.1, [9; 4])).collect())
    };
    let taken = finish_plans(&plans, Err(Missed::NotHere), older);
    assert_eq!(taken.iter().map(|one| one.as_ref().unwrap().width).collect::<Vec<_>>(), [6, 3]);
    assert_eq!(asked.take(), [2, 1]);
    let here = vec![Ok(solid(4, 2, [9; 4])), Ok(solid(2, 2, [9; 4])), Err(Missed::NotHere)];
    assert!(finish_plans(&plans, Ok(here), older).iter().all(Result::is_ok));
    assert_eq!(asked.take(), [1]);
}

#[test]
fn the_permission_is_asked_for_once_and_only_for_displays_that_can_be_taken() {
    let one = || two_plans().remove(1);
    let bad = || Err(Error::invalid("the rectangle is empty"));
    let asked = AtomicUsize::new(0);
    let allow = || {
        asked.fetch_add(1, Ordering::SeqCst);
        Ok(())
    };
    let taken = capture_each(vec![Ok(one()), bad(), Ok(one())], allow, |plans| {
        assert_eq!(plans.len(), 2);
        vec![Ok(solid(1, 1, [1; 4])), Ok(solid(2, 1, [2; 4]))]
    });
    let widths: Vec<_> = taken.iter().map(|one| one.as_ref().map(|one| one.width)).collect();
    assert_eq!((widths[0], widths[2]), (Ok(1), Ok(2)));
    assert_eq!(widths[1].unwrap_err().code, Code::Invalid);
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    let untaken = |_: &[compose::RegionPlan]| panic!("nothing may be taken");
    let refuse = || Err(Error::os_permission("screen-recording", "not allowed"));
    let refused = capture_each(vec![Ok(one()), bad(), Ok(one())], refuse, untaken);
    let codes: Vec<_> = refused.iter().map(|one| one.as_ref().unwrap_err().code).collect();
    assert_eq!(codes, [Code::OsPermission, Code::Invalid, Code::OsPermission]);
    let unasked = || panic!("nothing to ask for");
    assert_eq!(capture_each(vec![bad()], unasked, untaken)[0].as_ref().unwrap_err().code, Code::Invalid);
    assert!(capture_each(Vec::new(), unasked, untaken).is_empty());
}
