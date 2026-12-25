# Synthetic cases fixed before implementation. Run from the repository root.
source("crates/daemon/assets/quick/sample-size.R")
source("crates/daemon/assets/quick/stats.R")
source("crates/daemon/assets/quick/sample-visits.R")
v <- list(design="visits",purpose="next",unit="animal",outcome="Flow",source="Synthetic",
          power="80",alpha="5",fixed="20",loss="10",sd="10",rho="0.5",days="0,7,14",
          first="10,20,30",second="10,25,40",focus="pace",key_day="14",
          gaps="none",miss="0")
batch <- modifyList(v,list(design="batch",goal="each",count="3",
  name1="Area",name2="Weight",name3="Thickness",day1="14",day2="14",day3="14",
  use1="share",use2="share",use3="share",diff1="10",diff2="12.1",diff3="10.8",
  spread1="10",spread2="10",spread3="10",fail1="0",fail2="0",fail3="0"))
visit <- function(a,...) sandhill_size(modifyList(a,list(...)))$facts
reject <- function(...) inherits(try(visit(...),silent=TRUE),"try-error")
# Same-animal difference SD, difference of changes and incompatible batches.
stopifnot(visit_change_sd(10,.5)==10, diff(c(0,10))==10,
          reject(v,rho="1"),reject(v,rho="-.1"),reject(v,gaps="related"),
          reject(v,focus="day",key_day="3"),reject(v,second="20,30,40"),
          reject(v,days="0,7,7"),reject(v,first="1,2"),reject(batch,use2=""),
          reject(batch,fail1="100"),reject(batch,goal="all",rho=""),
          reject(batch,unit="well"))
a <- visit(batch)
stopifnot(identical(as.numeric(a$needed),c(17,12,15)),a$prepare==19,a$total==38,
          visit(batch,day2="7")$total==66,visit(batch,use2="separate")$total==66,
          visit(batch,fail1="10")$prepare==21,eval(parse(text=a$code))$total==38)
# The shared percentage must be applied just once, without intermediate
# rounding. Vary the retention, the correlation and the marginal SD.
set.seed(1845)
for(i in seq_len(as.integer(Sys.getenv("VISIT_CASES","256")))) {
  sd <- runif(1,.001,100)
  rho <- runif(1,0,.999)
  stopifnot(abs(visit_change_sd(sd,rho)^2-(2*sd^2-2*rho*sd^2))<1e-9)
  n <- sample.int(100,1)
  common <- sample(0:90,1)
  local <- sample(0:90,1)
  retention <- (100-common)*(100-local)
  m <- size_prepare(n,1-(1-common/100)*(1-local/100))
  stopifnot(m*retention>=n*10000,(m-1)*retention<n*10000)
}
if(requireNamespace("nlme",quietly=TRUE)) {
  saved <- .Random.seed
  p <- visit(v)
  stopifnot(p$n==20,p$total==46,abs(p$power-.80)<.02,
            identical(saved,.Random.seed),eval(parse(text=p$code))$power==p$power,
            visit(v,focus="day")$n==22)
  x <- matrix(rnorm(120),40,3)+rnorm(40)
  x[1:5,2] <- NA
  x[4:10,3] <- NA
  fit <- sandhill_stats$two_way(list(value=c(x),row=rep(LETTERS[1:3],each=40),
    group=rep(rep(c("A","B"),each=20),3),rep=rep(1:40,3)),
    list(repeat_is="subject",compare="control"))
  stopifnot(abs(visit_fit(x,0)-fit$overall$p[1])<1e-7,
            abs(visit_fit(x,3)-fit$comparisons$p_across[3])<1e-7)
}
if(requireNamespace("mvtnorm",quietly=TRUE)) {
  saved <- .Random.seed
  joint <- visit(batch,goal="all")
  stopifnot(joint$prepare==23,joint$power>=.80,identical(saved,.Random.seed),
            reject(batch,goal="all",day1="10"))
}
