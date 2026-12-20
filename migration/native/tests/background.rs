use serde_json::json;
use std::{time::{Duration,Instant}, thread};
use velyntora_engine::{ai, document::Document, pixels::Pixels};

fn wait(handle:u64,id:u64) {
    let deadline=Instant::now()+Duration::from_secs(180);
    loop {
        let status=ai::status(handle,id).unwrap();
        if status["done"]==true {
            assert!(status["error"].is_null(),"{status}");
            assert_eq!(status["ready"],true);
            return;
        }
        assert!(Instant::now()<deadline,"background inference timed out");
        thread::sleep(Duration::from_millis(20));
    }
}
#[test]
fn fp32_birefnet_runs_offline_preserves_other_layers_and_undo_and_rejects_stale_or_cancelled_results() {
    let Ok(model)=std::env::var("VELYNTORA_BIREFNET_MODEL") else { return; };
    let runtime=std::env::var("VELYNTORA_ORT").expect("runtime required with model");
    let mut d=Document::new(80,100).unwrap();
    d.state.layers[0].pixels.fill(0xff335522);
    let mut layer=d.state.layers[0].clone();
    layer.name="Imagen".into();
    layer.pixels=Pixels::new(80,100,0xffffffff);
    // A simple salient blue bottle on white, with a semitransparent strip.
    for y in 15..88 { for x in 18..63 {
        if (y>=30 && ((x as f32-40.)/23.).powi(2)+((y as f32-58.)/34.).powi(2)<1.) || (y<40 && (31..50).contains(&x)) {
            layer.pixels.set(x,y,0xff2060cc);
        }
    }}
    for y in 0..100 { layer.pixels.set(0,y,0x80ffffff); }
    d.state.layers.push(layer);
    d.state.active=1;
    let before=d.state.layers[1].pixels.clone();
    let options=json!({"task":"background","model":model,"runtime":runtime});
    let id=ai::start(81,&d,&options).unwrap();
    wait(81,id);
    assert_eq!(d.revision,1);
    assert_eq!(d.state.layers[1].pixels.get(0,0),0x80ffffff);
    let mut preview=vec![0;80*100*4];
    assert!(ai::preview(81,&d,&mut preview,80,100));
    assert!(preview.chunks_exact(4).any(|p|p[3]<255));
    ai::apply(81,id,&mut d).unwrap();
    assert_eq!(d.state.layers.len(),2);
    let mut removed=0;
    let mut min=255; let mut max=0;
    for y in 0..100 {for x in 0..80 {
        let old=before.get(x,y);let next=d.state.layers[1].pixels.get(x,y);
        assert!(next>>24<=old>>24);
        if next>>24!=0 {assert_eq!(next&0xffffff,old&0xffffff);}
        if next>>24<old>>24 {removed+=1;}
        min=min.min(next>>24);max=max.max(next>>24);
        assert_eq!(d.state.layers[0].pixels.get(x,y),0xff335522);
    }}
    assert!(removed>0 && max>min,"the real model must produce a nonconstant foreground mask");
    d.try_undo().unwrap();
    for y in 0..100 {for x in 0..80 {assert_eq!(d.state.layers[1].pixels.get(x,y),before.get(x,y));}}
    let stale=ai::start(81,&d,&options).unwrap();
    d.resize_canvas(82,102,4).unwrap();
    wait(81,stale);
    assert!(ai::apply(81,stale,&mut d).is_err());
    ai::cancel(81);
    let cancelled=ai::start(81,&d,&options).unwrap();
    ai::cancel(81);
    let deadline=Instant::now()+Duration::from_secs(15);
    while ai::status(81,cancelled).is_ok_and(|s|s["done"]!=true) {
        assert!(Instant::now()<deadline);thread::sleep(Duration::from_millis(10));
    }
    assert!(ai::apply(81,cancelled,&mut d).is_err());
    ai::cancel(81);
    println!("BIREFNET_FP32_OK: soft alpha, preview, cancellation, stale guard, exact undo");
}
